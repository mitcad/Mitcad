<!-- SPDX-License-Identifier: MIT -->
# Reading a library in Insert from Library (mitcad#7269)

Insert from Library paints the tiles, the selection and the group's row
first. The details of the selected component and the tiles' pictures are read
on threads of the pool and shown when they come. The window's commands and
placing: [library-place-component.md](library-place-component.md).

## One component is asked

- `componentQuestion` (`app/files/Libraries.hpp`) is the `library_show` of
  one component: `component`, and `manifest_components` false. With an empty
  component it asks for the library's versions alone, which reads no design.
- Insert from Library, Components in This Design, the browser's component
  menu, the Build commands' fastener rows and Libraries all ask that way.
  Only `mitcad-cli library show` lists the whole library.
- A component's versions come with its details. A second question follows
  only when another version is the one to show (a link's, one chosen by
  hand, a newer one of the Community library).

## The order of the answers

`SelectedDetails` (`app/library/SelectedDetails.hpp`) reads the details:

- One reading at a time. A selection made meanwhile takes its turn when it
  ends; those passed over are not read. While an arrow key is held down the
  reading waits 150 ms after the last step (`PartGrid::keyHeld`).
- An answer goes only to the selection that asked for it. What was read is
  kept while the window is open, so coming back to a component shows its
  details at once. An update or a changed source forgets it.
- Until the details come, the area has the name on the tile, and after half
  a second "Reading the component…". Insert is off.
- Enter or a double-click before that is kept (`whenShown`) and inserts that
  component when its details are shown; another selection drops it. Pressed
  twice it inserts once.
- A closed window gets no answer.

`library_search` reads no design on the UI thread (`read_designs` false).
When it answers `designs_unread` (a part number searched for, or the user's
own part numbers, in a library without an index), the same search runs once
more outside the thread, and the tiles are listed again if it finds something
else.

The form of a component in the Replace Component window is asked on the UI
thread after the details, because it reads the design open in the window; the
answers are kept while the window is open.

## The pictures

`PartGridModel` asks for a picture when a view paints its tile. Up to eight
are read at a time (`app/library/TilePictures.hpp`), the last ones asked for
first, one `library_preview` with `pictures` for each library version.
Another group, search or filter drops the wishes of the tiles left. The Build
commands' picker has the same grid.

## Log lines

- `Library details asked: <library>/<component>`: one design is read for the
  details. None for details that are kept.
- `Library browser selected <library>/<component>: version …`: the details are
  shown. A script that uses them waits for this line.
- `Library browser: <library>/<component> is inserted as its details come`.
- `Library browser empty: the part number is looked for`.
- `Computing library details started` and `Computing component pictures
  started`, each with its `done`: the UI tests' waits for an idle application
  and their sync wait for both.

## Tests

- `core.vcs`: `library_show_7269` counts the designs read and the openings of
  the repository, and compares one component's answer with the whole
  library's.
- `app.unit`: `selected_details` (`app/tests/selected_details.cpp`): late
  answers, held arrow keys, a double-click before the details, the window
  closed, the pictures of a version asked together.
- `tools/ui-library-select-test.sh`, `app.ui-windows-library-select` and
  `app.ui-macos-library-select`: `tools/ui-scripts/library-select.mitcad-ui` on
  a library of 48 components. `tools/ui-scripts/library-select.py` makes the
  library and checks the order of the log.
