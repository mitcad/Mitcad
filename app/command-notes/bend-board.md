<!-- SPDX-License-Identifier: MIT -->
# Bend Board (mitcad#6988)

**Bend Board** (`solid.bend_board`, `commands/BendBoardCommands.cpp`; the
model's `bend_board`, `core/model-api/src/reference/manufacturing.md` "Bend Board") is in
the Solid tab's Modify group, its own button directly after Kerf Cuts, not
pinned, found by the search also as `kerf`, `bend`, `wood`, `fold`, `curve`
and `hinge`. It bends a board that Kerf Cuts cut around each kerf. Its icon
`bend_board` is the timeline's too (`featureIcon`).

- Inputs: *Board* (`board`: one body, no mesh bodies; activates on a body
  pick, `ActivateOnPick`), *Bends* (`bends`: a list with a row per Kerf
  Cuts of the board that no other Bend Board bends yet, in timeline order,
  suppressed ones and those after the timeline marker left out; the rows follow the board, so the list has no
  Add button), each row a check named by its Kerf Cuts (`use`, on, the
  check's label is the feature's name) and its *Amount* (`amount`, a number
  from 0 to 100 with a slider beside it, `100`), and *Fixed* (`fixed`:
  From End, Other End).
- Choosing the board lists its rows, all checked, at 100; a Kerf Cuts left
  for a later Bend Board is unchecked. The definition has one bend per
  checked row (`bends: [{kerf_cuts, amount}]`), `fixed` only for Other End.
  Nothing checked is refused (`Check at least one Kerf Cuts to bend.`), a
  board without a Kerf Cuts left too.
- The result note, one line per bend from the preview report's `bend_board`
  (as the `bend_board` query gives it): `KerfCuts1: bent 45° of 90° · 1
  hinge at 45° · kerfs 0.738 in open` (the hinge count is a `%n` text, the
  line has it only while the bend is partial), at 100: `KerfCuts1: bent 90°
  · kerfs 0.09 mm open · radius 280 mm` (the radius only at 100 and with
  two kerfs or more; a kerf with no opening left says `kerfs closed`). A
  Kerf Cuts on the face opposite to the first bend's (the report's
  `other_way`) ends its degrees with `the other way`: `KerfCuts2: bent 90°
  the other way · kerfs 0.09 mm open`, and on a partial line `bent 45° of 90°
  the other way · 1 hinge at 45° · …`. A target past 360° (a helix) says the
  turns in place of the degrees, `KerfCuts1: turns bent: 1.5 · …` (partial:
  `turns bent: 0.9 of 1.5`; the number after the words, as it may have
  decimals, which `%n` does not take), and carries no `the other way`.
  Lengths in the document's unit, three significant digits, with a
  nonbreaking space before the unit (in the log too).
- Each result line is one whole text of the catalogs, a text for each kind
  of bend (`bendResultLine`, `commands/BoardResultLines.cpp`; Kerf Cuts'
  lines are `kerfCutsResultLines` there): only names, numbers and sizes go
  into its placeholders, never another translated text (mitcad#7087).
- Live preview of the bent board; OK adds `BendBoard1` (`Added bend board,
  2 bend(s)` in the log, the count of checked rows). Editing it loads the board (where its first Kerf
  Cuts cuts), the bends at their Amounts (checked) and the board's other
  Kerf Cuts that no other Bend Board bends, unchecked, then previews it.
  Picking the board again while editing (its click takes it off, the next
  puts it back) lists the edited Bend Board's own Kerf Cuts again with the
  rest (only those of other Bend Boards are left out); a Kerf Cuts already
  listed keeps its check and Amount.
- Logged: `Panel Bend Board label bends.0.use: KerfCuts1`, `Preview Bend
  Board: ok`, `Panel Bend Board note result: …`.
- **Tests**: `tools/ui-bend-board-test.sh` (the V-fold board in an inch
  design, a top and a bottom Kerf Cuts: the rows, the other way line, Amount
  50, the result line in inches, OK, the saved bend `turned_deg` 45 and
  `other_way`, editing loads it, the board picked again keeps the rows, a
  second Bend Board lists nothing, and with the marker rolled back the Kerf
  Cuts after it is not listed) and the Solid tab's
  `tools/ui-solid-menus-test.sh`; `tools/ui-bend-board-note-hover-test.sh`
  has the pointer over the result note while the preview computes
  (mitcad#8087). No Windows or macOS UI test of its own.
