<!-- SPDX-License-Identifier: MIT -->
# Build: how profiles are joined (mitcad#7472)

A library lists ways of joining two profiles with real parts: a connector's
body or none, its screws, and the holes of both profiles
([Connections](../../core/model-api/src/reference/build.md#connections),
[docs/libraries.md](../../docs/libraries.md#connections)). The model plans,
makes, replaces and removes them; the UI asks, shows and says.

| Command | What is new |
|---|---|
| `build.profile` Profile | **Connection** (`connection`), below the placement; **Flip Connection** (`connection_flip`), **Delivered Mounted** (`connection_mounted`), **Both Ends** (`both_ends`) |
| `build.line_frame` Profile Frame | **Connection** for every joint of the frame, with Flip Connection and Delivered Mounted |
| `build.connector` Connector | a connected junction can be selected; connections among the connectors; None; Delivered Mounted; **All Similar Junctions** (`all_similar`) |
| `build.cut_list` Cut List | **Code at End A** and **Code at End B**, each hole's side and distance in Machining |

- **The candidates** are the catalog's (`build::Catalog::forJunction`,
  `refusal`), from `library_build_candidates` with the junction, or with
  `meets` of `build_preview` before the profile is placed. The entries of
  `connections` become `Part`s with `connection` set; `connectionRef()` gives
  the command's field. A pictured tile's image is `library_preview` of the
  connection's id.
- **Connection's row** (`connectionInputs`) is a choice tile like
  Component's, for Profile and Profile Frame. It is there while profiles meet
  (`Shared::Joining::meets`), so not on a plane or a face. A click opens the
  component picker (`connectionRequest`): None and the ones that fit. The
  choice is kept by the two slot systems (`Shared::lastConnection`, for the
  session) and offered again; where it does not fit, the panel says why.
- **Only what fits is listed** (mitcad#8172), in Connection's picker and in
  Connector's (`junctionParts`): what does not fit is left out, whatever the
  reason, so the search, the filters and the groups' counts are of what is
  listed. A component or connection that fits but whose library needs a newer
  MitCad stays, dimmed with that reason (`fittingAnswer`,
  `library/JunctionParts.*`: `needs_mitcad` in `refused` and
  `refused_connections`). Where nothing fits, the picker says so in one
  sentence below None (`PickerRequest::nothing`, `EmptyFacts::nothing`), and
  so do Connection's tile and Connector's panel, at a connected junction too.
  When a library could not be read, all three say which and why instead
  (`junctionNotes`: the command's `error`, then its `unread` clones;
  `PickerRequest::problem`, `EmptyFacts::problem`). Connector's panel has it
  as a quiet line too when other libraries' connectors fit (`junctionSays`). MCP and the command line
  still get all the refused ones with their reasons.
- **The preview** (`joinedOf`): `build_preview` with `connection`, made by the
  model on a copy of the design. The parts are in the preview's shape, the
  holes of both profiles are outlines in the removing color
  (`build::holeOutlines`). A connection that does not go there leaves the
  profile's own preview and says why in a warning; Place then sends the
  profile without it. The warnings are notices with places, painted on hover
  as every notice's.
- **A thread that needs no drill** (mitcad#8176): where the core bore is as
  wide as the thread's drill or wider, the model makes a Thread feature on the
  bore's wall in place of a Hole feature, for a connection, a connector's end
  machining and End Machining in Ends alike. The panels, the preview's outlines
  and the Cut List show it as the drilled hole, with the drill's diameter,
  since the answers do; the timeline shows a Thread. A design saved with the
  failed Hole gets the thread when the connection is chosen again (None, then
  the connection, since Connect stays off for the one that is there) or End
  Machining is set again, not by recomputing.
- **Both Ends** shows once the preview says that the other end meets a
  profile too (`other_end`).
- **Connector** starts at a junction without a connector. When all are
  connected, it starts at the first, as it is. The tile shows what joins the
  junction now (`joinedNow`; an older connector that no library has shows by
  its name). Connect stays off until another is chosen. A change sends
  `build_connect` with `replace`, None `disconnect`. While a change is
  previewed, the connector there now is hidden (`Inspection::hides`).
- **All Similar Junctions** counts the junctions whose `alike` is the same and
  that are joined as this one is (`similarJunctions`); its label has the
  number. It sends them as `junctions`.
- **Profile Frame** shows *Different connections* while the joints differ;
  they stay as they are until one is chosen.
- **Lists.** `CutListTables.cpp` (`machinedHoleText`) writes a hole as `Ø4.5 mm
  through from its +X side, 10.0 mm from End A`, one into an end as `M5 Ø4.2 ×
  15.0 mm at End A`, a counterbore as `…, counterbore Ø10.0 × 5.5 mm` before
  the side: sizes in the design's unit with nonbreaking spaces, the ends as
  their columns name them. A side has no name of its own in Build; it is named
  by the profile's axis it faces along, written as Direction writes an axis
  (`+X`), with *its* since the design's axes are written the same way. The
  code columns show only when a part has holes at an end, and the holes no
  code covers follow as `own work: …; …`. A supplier's code stays as the
  library gives it. Copy, CSV, text and PDF take the
  same table. The Order List names the codes of the profiles it leaves out.
- **One form for the panels and the list** (mitcad#7789). Ends and Connector
  show holes by the same `build::machiningText`; a preview's hole has no
  place, so its side or end comes from its mount frame. A connection's hole
  sizes are `build::holeText`'s. A joinery cut reads `Half-lap 148.0 × 24.0 ×
  148.0 mm` (`joineryText`, by Connector's and Wood Joint's names; Connector's
  preview puts the member before it), an end's cut
  `45° about +X` (`endCutText`), also in the panels (`End A 45° about +X`).
  Sentences name an end End A or End B (`build::endLabel`), the model's
  messages too. Except for the lists' own rows, log lines keep the reply's
  form: `machining D6.8 x 15 M8 at end a`, `ends A 45 deg (x)`, `meets end b`.

Logged for UI tests: `Part picker empty: nothing fits` (`the libraries could
not be read` with an error); `; connection <id>: <n> made, <n> part(s), <n> hole(s)[,
warned: …]; other end yes|no` or `; connection refused: <why>` at the end of
`Inspect Profile`; `BUILD connection chosen for <systems>: <key>`; `BUILD
profile frame <frame>: connection <key>|none|mixed`; `Placed with <n>
connection(s), leading component(s) […]`; at a connected junction `Inspect
Connector: asks: The profiles are joined this way already…` (what joins them
is the `part` of `Panel Connector choices: …`); `Inspect Connector: …, takes
away <n> connection(s)`, `…, preview <name> at <n> junction(s): <n> part(s),
<n> hole(s)`; `Connected <name> at junction <id>
(<kind>) as <component>: <n> added[, at <n> junctions][, in place of the one
there]`; `Connection taken away at <n> junction(s) like <id> (<kind>)`; and at
the end of `Cut list row: …`, `, codes A <text>|none, B <text>|none` (the
row's machining and codes with ordinary spaces).

Tests: `tools/ui-build-connections-test.sh`, on Windows
`app.ui-windows-build-connections`, on macOS `app.ui-macos-build-connections`:
one input script, `tools/ui-scripts/build-connections.mitcad-ui` (a crossbar
placed with a connection at both ends, changed at both junctions in Connector,
the pickers without what is made for another slot system, a profile's end where
nothing fits, the codes in the Cut List). `app.unit`, `part_picker_data`: what
the pickers list of an answer (`junctionPartsTests`), and what they and
Connector's panel say where nothing fits or a library cannot be read
(`junctionNotesTests`); the clones that cannot be read are made in
`core/vcs/src/tests/library_build.rs`. `tools/ui-build-connections-look.sh` takes the
pictures of the panel, the picker and each connection. The model's tests are
named in the API reference.
