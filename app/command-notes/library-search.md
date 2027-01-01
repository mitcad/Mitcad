<!-- SPDX-License-Identifier: MIT -->
# The search and the filters of the component picker (mitcad#7929)

Insert from Library (`LibraryBrowser`, `app/files/LibraryDialogs.*`) and the
Build tab's component picker (`PartPicker`) have the same two rows over the
tiles. Both are the part grid's (`PartGrid`, `app/library/PartPicker.*`).

## The two rows

1. The search field, as wide as the tiles, with **Filters** at its end
   (`makeSearchRow`, `library/PartGridLook.*`). The keyboard is in the field
   when Insert from Library opens. Alt+S comes back to it.
2. `PartFilters` (`library/PartFilters.*`): a chip for each filter in use, how
   many components the filters hide in the group shown, **Show All**, and at
   the right end the tiles' size (Alt+T). The row has its height without a
   chip too, so that the tiles stay where they are. It wraps (`FlowLayout`)
   where the window is narrow.

A tile's star and Ctrl+D star a component; the row has no button for it.

| Control | Key | Object name |
|---|---|---|
| **Filters**, with the number of filters in use | Alt+F | `partPickerFilters` |
| its panel | | `partPickerFilterPanel` |
| **Show All**, in the panel | Alt+H | `partPickerFilterShowAll` |
| a chip, its value and its × | | `<filter>Chip`, `<filter>ChipValue`, `<filter>ChipRemove` |
| what is hidden | | `partPickerHidden` |
| **Show All**, in the row | Alt+H | `partPickerShowAll` |
| a misspelled word's correction | | `partPickerCorrected` |

## The panel

**Filters** opens a popup under itself. Esc, or a press elsewhere, closes it
and not the window. A change takes effect at once and the panel stays open.

| Row | Key | Object name | Where | Until the user chooses |
|---|---|---|---|---|
| **Units** | Alt+N | `partPickerUnits` | both ([library-units.md](library-units.md)) | the default units |
| **Standards** | Alt+A | `partPickerStandards` | both | the system's country |
| **Supplier** | Alt+R | `partPickerSupplier` | both | the shops in Preferences |
| **System** | Alt+Y | `partPickerSystem` | both | All |
| **Source** | Alt+O | `librarySource` | Insert from Library | All, or the command's |
| **License** | Alt+L | `libraryLicense` | Insert from Library | All |
| **Show Pro and Enterprise libraries** | Alt+E | `librarySubscriber` | Insert from Library, while MitCad Cloud shows those | off |
| **Only components for pipes** | Alt+P | `libraryPipes` | Piping Component | on |

- A row that has nothing to choose from is left out (`setOffered`), and a
  filter left out counts as not in use.
- From the window the key of a row opens the panel at it, as a press on the
  chip's value does. Source and License have a key in the open panel only:
  Alt+O is Groups and Alt+L is Linked in the window. So has Alt+P, which is
  Copy there.
- The × of a chip sets its filter to All. **Show All** sets every filter to
  All. It has one label, key and tooltip in the panel, in the row and in an
  empty list (`PartFilters::showAllLabel`, `showAllTip`; mitcad#7983). The
  open panel is a popup, which takes the keys. While an empty list has the
  button, the row has none (`setListShowsAll`).
- Show Pro and Enterprise libraries is no filter: it adds components, so it has
  no chip, is not counted and stays as it is.
- The number of hidden components is of every filter together, each component
  once, in the group shown.

The caller adds its own fields: `addChoice` (a list and its entry that hides
nothing), `addSwitch` (a check box that is a filter while it is on) and
`addOption` (one that is no filter). `changed` tells which fields the user
changed; Show All tells all of them once.

What Source, License and the pipes leave out goes to the grid marked
(`PickerPart::leftOut`), so that it is counted and an empty group can name it.

**License** (`library/LicenseChoices.*`) lists All, the licenses that MitCad
knows, any other that a listed component has, and No license. The details name
the license of the component before it is inserted, or say that it has none and
that its author has not said how it may be used. The rules for publishing are
as before.

## The search

The words may be of the interface's language too
([library-search-language.md](library-search-language.md), mitcad#7930).

One implementation, in Rust: `core/vcs/src/library/search.rs`. What it finds
and what it puts first is in the API reference
([Searching components](../../core/model-api/src/reference/linked-designs.md#searching-components)).

- Insert from Library asks `library_search`. The rows of a component come from
  its library's index, so no design is opened while the user types.
- The Build tab's picker asks `library_match` with the parts that it has.
- MitCad Cloud is asked with the answer's `cloud_text`, and in another language
  with its other `cloud_texts` after it. The components it finds
  go through `library_match` too, with `found` set, for their place in the
  order: MitCad Cloud knows their sizes and the application does not.
- Within components that match alike, those with a star come first.
- **A misspelled word**: the grid says `Showing results for “screw”`. Insert
  from Library takes the correction only when MitCad Cloud finds nothing by the
  word as typed.
- **A size in the search** is the one that Place Component starts with
  (`startRowOfSearch`, `library/RowDetails.*`): the row that the search names,
  or of several (`M5`) the one most like the component's default. Of those
  only the first option counts as chosen, so a hole that is clicked may still
  choose the length.

## An empty list

`emptyList` (`library/EmptyList.*`) says why, over the tiles, and gives a
button where one helps:

| Why | Button |
|---|---|
| The filters hide what was found in this group | **Show All** |
| Nothing in this group: `Nothing in Wood. 12 in all components` | **Show in All Components** |
| the same, hidden there by the filters | **Show All** |
| No component library is on this computer | **Update** |
| Nothing fits where the profiles meet (Connection, Connector; mitcad#8172), below None when that is listed | |
| The libraries could not be read, there too: their error | |
| MitCad Cloud could not be reached | **Try Again** |
| Nothing by these words; no favorites yet; still reading | |

With Source on Community, what MitCad Cloud answered comes before what the
filters hide.

## Log lines

- `Part picker filters: Metric only, Europe; 6 hidden in All components`
  (`none; 0 hidden in …`): the chips and the number, when they change.
- `Library browser source: own`, `Library browser license: MIT` (`all`,
  `none`): chosen by the user.
- `Part picker search read as 'screw'`: the correction.
- `Library browser empty: …`, and in the Build tab's picker `Part picker
  empty: …`: `6 hidden by the filters in Wood`, `nothing in Wood, 12 in all
  components`, `nothing in Wood, 4 in all components hidden by the filters`,
  `nothing fetched yet, press Update`, `the Community components were not
  read`, `the Community components are being read`, `the part number is looked
  for`, `no favorites`, `nothing found`, `nothing fits`, `the
  libraries could not be read`, `no components in Wood`.
- `Library browser start size M5x20 from the search`.

## In a UI test

While the panel is open the window's own keys do nothing, as for a user. In a
`.mitcad-ui` script press `button '^Filters$' partPickerFilters`, choose with
`qt-choice partPickerUnits 'All'`, and press `key Escape` before the window's
keys are used again. In a shell test `alt+n` opens the panel at Units.

## Tests

- `core/vcs/src/tests/library/search_7929.rs`: what a search finds and what
  comes first, on names of real parts; `library_match`. `search.rs`: the words
  of a text, and the time of a search in a thousand components.
- `app/tests/part_grid_look.cpp`: `filtersTests` (the chips and their number,
  ×, Show All, a filter not offered), `searchRowTests` (nothing cut at the
  narrowest width, the panel's rows).
- `app/tests/part_picker_data.cpp`: `licenseListTests`, `emptyListTests`.
- `app/tests/row_details.cpp`: the size a search starts with.
- `tools/ui-library-filters-test.sh`: each filter in the panel, Esc, a chip's
  ×, a group with nothing for the search, `M5x20` to Place Component.
- `tools/ui-supplier-us-test.sh`, `tools/ui-library-link-test.sh`: the units,
  the region and the supplier through the panel; a link past the filters.
- `tools/ui-tube-picker-test.sh`: the Build tab's picker.
- `tools/ui-library-units-look.sh <dir>`: the pictures for a reviewer.
