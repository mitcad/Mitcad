<!-- SPDX-License-Identifier: MIT -->
# Insert from Library without options: Place Component for every component (mitcad#6923)

A library component's size and options were chosen in two places: in Insert
from Library's window and, for a component with mount frames, again on Place
Component's card. Now the window finds the component, and the card has its
sizes and options for every component, with the component in the view.

## The card for every component

- **Insert** starts `insert.mount_part` (`MainWindow::browseComponents` fills
  `MountPart`) whether or not the manifest lists mount frames.
- **Without a mount frame** (`placesByFrame` is false,
  `commands/MountCommands.cpp`): the component shows at the origin
  (`analysis_shape` `mount_preview` without `mount`). Place On, Mount Frame,
  Rotate, Offset, Flip and Show Origins are not shown; the options and
  Modeled Threads are. **Place** (Enter) runs `insert_component` with
  `ground_first`, in one undo step, says what the drop-in always said, fits
  the view (`MountPart::droppedIn`) and closes the card. **Esc** places
  nothing. Such a card does not stay for the next one
  (`CommandDef::repeatsNow`, `staysOpen()`), so its second button says
  Cancel, not Close.
- **With mount frames** the card is as before.
- **The options** (`library/PlacingOptions.*`): the design's form or the
  table's choosers with the Standard and Supplier filters, and under them the
  designation (`placingDesignation`; not where the design's form shows it,
  mitcad#7050) and Supplier Articles (n)…
  (`supplierPartsButton`), also for a component of one size whose row gives
  them. `library/RowDetails.*` asks for these (`library_configure`), for the
  card and for the window that Replace Component opens. A card with nothing
  of them has no section.
- **The size it starts on** is the one that came with the choice
  (`library.config`), else the table's default; the Supplier filter starts as
  the window's.

## The window without options

`LibraryBrowser`'s first argument says where the size is chosen:

- `LibrarySizes::OnCard`, for Insert from Library, Community Library and a
  link of the web: no size, options, form, filters of the size, designation,
  articles or Modeled threads. The component's design is not read for them:
  the window asks neither `library_configure` for the size nor the `form`
  query. The picture, the details, the votes and Report, Version, Part,
  Linked and Copy, and Download or Insert stay.
- `LibrarySizes::InWindow`, for Replace Component's **Choose…** and Mount
  Component's From Library…, which no card with the options follows: all of
  them, as before.

**A size that comes with the choice** (`takeStartRow`) is named in the
details and handed to the card: the web link's ("Size from the link"), a
tile's that is one row, the one row that the search found ("Size from the
search", `startRowOfSearch`: an article number of one size, words that only one
size has, or of several sizes that the search found the one most like the
default, mitcad#7929) and the one row of the component that has a star. The search looks
for a part number (`library_search` with `part_number`) when its words find
no component and it has three characters or more with a digit among them.

## The window's size

`files/LibraryWindowSize.*` (plain Qt Core): 80 % of the screen's available
area in each direction, at most 1600 x 1000 and at least 1180 x 680 where the
screen has the room. The window opens on the main window's screen, centered
over it and whole on it. Of a large window's room the tiles get the most
(`libraryDetailsWidth`, used by `splitDetails`).

A size the user gave it is kept in the setting `libraryBrowser/size` when the
window closes, also for the next start, as Edit Parameters keeps
`parameters/geometry`. One larger than the screen is brought into it. Restore
Default Layout resets neither of the two. Replace Component's window opens
the same way.

## Logs

- The window: `Library browser window opened at 1536x864 (default size|kept
  size), wholly|not wholly on a screen`, `Library browser window size kept:
  1240x760`, `Library browser start size <row> from the link|the tile|the
  search|a star`, `Library search '<text>' as a part number: <n>
  components`. `Library browser selected …, size <row>|-` has the size that
  came with the choice.
- `Insert from Library: <library>/<component> has no mount frame: Place
  Component at the origin`, then, placed, `…: dropped in at the origin`.
- The card: `Placing options of <library>/<component>: <options>|none`,
  `Placing options row <row>: designation <text>; supplier part numbers
  <list>|none`, `Inspect Place Component: place part <name>: no mount frame,
  shown at the origin with options <options>, Enter drops it in`, `Placed
  component <name> with options <options>`. With the places logged for the UI
  tests, `Placing options <label> at x,y` for each chooser and `Placing
  options articles at x,y`, again when the panel scrolls.

## Tests

- `tools/ui-library-card-test.sh` with
  `tools/ui-scripts/library-card.mitcad-ui`: a component with sizes, one
  without options and a copy, none with a mount frame; Esc; a size found by
  its article number; the window's size kept; a size chosen in Replace
  Component's window.
- `app.unit`: `row_details` (the size of a search and of a star, the
  designation and the articles).
- `tools/ui-library-test.sh`, `tools/ui-library-threads-test.sh`,
  `tools/ui-library-link-test.sh`, `tools/ui-library-form-test.sh`,
  `tools/ui-part-options-test.sh` and the other tests that insert from a
  library choose on the card.
- `tools/ui-library-card-look.sh <dir>`: the window at two screen sizes and
  the card without a mount frame, Floating and Docked, light and dark, for a
  reviewer.
