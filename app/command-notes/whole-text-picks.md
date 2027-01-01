<!-- SPDX-License-Identifier: MIT -->
# Every letter of a text picked: the text (mitcad#7368)

A sketch text extruded letter by letter lost its link to the text: the
start of Extrude and Emboss, a whole sketch, a frame and clicks gave one
profile per letter (`r{t5.g0.c0}`, …), and a longer text later left its new
letters out. An input that evaluates its profiles together now keeps every
complete text as one entry, `r{t5}`
([A whole sketch text as one profile](../../core/model-api/src/reference/sketch-projections.md#a-whole-sketch-text-as-one-profile)),
which follows the text and leaves the openings in its letters open. Preview
and commit send the same entry.

`framework/TextProfiles.*`: `textProfilesOf` reads the texts of a sketch
from the `profiles` query with `texts` (their ink, their openings, whether a
feature uses a letter), asked only where a region's key names a letter's
curve (`namesLetter`). `withWholeTexts(before, after)` puts the text in the
place of its letters, per sketch, occurrence and text, when `after` holds
all of its ink and one of the letters is new; a stroke that other curves cut
counts as all of its pieces. `CommandSession` calls it
(`takeWholeTexts`) after the selection before the command is taken, a click,
a double-click, a frame and Invert Selection, and logs `Extrude Profiles:
every letter of a text picked, taken as the text`.

- **Which inputs**: `InputDef::withWholeTexts()`. Profiles of Extrude (also
  as a surface), Revolve, Sweep and Helix, solid and surface, Emboss, Sheet
  Cut, Patch's Boundary, Living Hinge, Cell Grid's Profiles and Keep-Out
  Profiles, Perforate's Outline, Support Regions' Profiles, and the Profiles
  of the terrain panels' Boundary (Extract Contours, Terrain Volume;
  mitcad#7533).
  Face takes a text while its Operation is Join; as New Body each region is
  a panel with a slot of its own, so it starts with one region, keeps the
  letters picked, and its Operation turns a text into its letters
  (`withLettersOfTexts`) and back. Loft's sections take one region each.
- **The start** (`commands/ProfilePicks.cpp`, `startProfiles`): a sketch of
  one unused text and nothing else starts with the text, also where a line
  across it makes its closed curves cross; the outline set's complete texts
  are one entry each; the commands that take one region take the text of the
  letter, or of the opening, they would take. A text with a used letter, a
  QR code and a sketch whose other closed curves cross start as before.
- **A part stays a part**: some letters are the letters picked, and an
  opening clicked stays an entry of its own beside the text. A letter
  clicked out of the text leaves the others, each its own entry (mitcad#410);
  clicked back in it is the text again.
- **Frames**: a frame that takes a letter leaves the text's openings out
  (`withoutFramedOpenings`), a plate around the text stays in when the frame
  took it. In a selection made before the command an opening that was
  clicked is told from a framed one by the point clicked (`SelectionItem::at`).
- **Saved features** keep the profiles they were saved with: editing one
  changes its letters into the text only when a letter is picked that
  completes it.

Tests: app.unit `profile_picks.cpp` (`completeTextTests`: the starts, two
texts, a plate around, a split stroke, a part, an opening, letters out and
in, occurrences, saved letters), the UI test `ui-whole-text-picks` (the
reported steps in the Floating and the Docked layout, a click on the text's
outline, and a frame in Support Regions), `ui-sheet-perforate` (letter by
letter into Perforate's Outline), and the model's and the real kernel's
named in the API reference.
