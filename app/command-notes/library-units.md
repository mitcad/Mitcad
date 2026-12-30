<!-- SPDX-License-Identifier: MIT -->
# The Units and Standards filters of the component picker (mitcad#7713, mitcad#7833)

The part grid (`PartGrid`, `app/library/PartPicker.*`) of Insert from Library
and of the Build tab's component picker shows metric components, inch
components or both, and the components of one region's standards or of all.
Which a component is comes from the library commands' `unit_system` and
`standards_regions`
([metric and inch](../../core/model-api/src/reference/linked-designs.md#metric-and-inch-components),
[standards by region](../../core/model-api/src/reference/linked-designs.md#standards-by-region));
the filters only compare.

## The filters

Two rows of the panel that **Filters** opens
([library-search.md](library-search.md), mitcad#7929):

| Control | Key | Object name | Choices |
|---|---|---|---|
| **Units** | Alt+N | `partPickerUnits` | All, Metric only, Inch only |
| **Standards** | Alt+A | `partPickerStandards` | Europe, North America, Korea, Japan, China, India, All |

- **Standards** lists only the regions that a listed component names, the one
  in use and All (`standardsOffered`). Its width is that of the longest from
  the start, as Insert from Library's parts come page by page.
- What they hide is in the number beside the chips, a component once, also
  when both hide it. **Show All** and **Reset** set both to All.
- Insert from Library always has both. A Build command's picker has Units when
  a listed part is metric or inch, and Standards when one names a region other
  than `international`.
- Replace Component and Mount Component open the window with the sizes in it,
  whose Supplier Articles has Alt+A: there Standards has its key in the open
  panel only (`dropStandardsKey`).

The name System was taken by the slot and grid systems, and Standard by the
filter of the sizes, which this one leaves on All.

## The choices

| Filter | Code | Setting | Until the user chooses |
|---|---|---|---|
| Units | `library/PartUnits.*` | `partPicker/units`: `both`, `metric`, `inch` | the default units for new designs (in and ft: inch; the rest: metric) |
| Standards | `library/PartRegions.*` | `partPicker/standards`: `all`, `europe`, `north_america`, `korea`, `japan`, `china`, `india` | the country of the system's locale, which `supplier_shops` is asked with too (`standardsOfCountry`); All for a country of no region |

Both are plain Qt Core, and read whenever the parts are set. Only the user's
choice is kept, Show All's too. One picked in the list is kept also when it is
the one already shown (`QComboBox::activated`, mitcad#7794): Metric only
picked while the default units show it stays when they change to inches.

`MITCAD_STANDARDS_REGION` (`europe`, `all`, …) stands in for the system's
country. The UI tests' libraries set it to `all`, so that no test depends on
the machine's locale; a test of the filter sets another, or unsets it and sets
its own locale.

## What they leave alone

- `unit_system` `both` and null; `standards_regions` null and with
  `international`: always shown.
- Favorites and In this design (`PartGrid::choicesApply`): what the user has
  starred or placed shows there, with its number.
- A web link's component, and one whose library was just downloaded from its
  own tile: `reveal` with `anyChoice` sets the filter that hides it to
  everything in that window and keeps no choice. A Build command's chosen part
  does not: the filter would never be on.

## The numbers

The groups' numbers are under both filters, as under the others. Unlike those
the two are on without the user's doing, so they are no part of
`PartGrid::filtering()`: the empty Favorites and the groups whose Community
components are still to come stay. A group with nothing left and nothing to
come goes from the tree.

The components still to come are counted by MitCad Cloud. Insert from Library
asks it for the counts under the two choices (`LibraryBrowser::followChoice`,
`community_groups` with `units` and `region`) when a choice changes and after
Update. A service that does not count so is asked once in a window. Its groups
with components to come, and All components, show `(…)` instead of a number
until they are read (`m_uncounted`; in the log `(...)`).

## The name of a new placement

A size can have a standard of several regions (`rows`' `standards`). With
Standards on North America, Korea, Japan, China or India, a new placement
starts with the row's first standard of that region (`regionStandardOfRow`,
by the component's `regions_by_standard`), given as `library.standard`. With
Europe and All, and where the row has none of the region, the component's own
order holds. A standard that the user picks in the sizes' Standard filter wins.
The designation on Place Component shows the same name; a design's own form is
asked for it with `library.standard` (`componentform::askForm`). The window of
Replace Component and Mount Component shows the size itself: another choice of
Standards there names it anew (`LibraryBrowser::nameByRegion`).

Edit Options reads the placement's own standard and never the filter.

A Build command (mitcad#7938) sends the filter's region as `standards_region`
(`placedStandardsRegion`, nothing with Europe and All) with its `part` and
`connection` (`build::Part::ref`, `connectionRef`) and with a mount. The model
finds the standard and keeps it with the part
([the API reference](../../core/model-api/src/reference/build.md#the-standard-a-part-is-named-by)),
so that the screws and nuts it chooses itself are named by the region too. The
sizes in the Build pickers have no Standard filter.

## Log lines

- `Part picker units inch`, `Part picker standards europe`: chosen by the
  user, now kept.
- `Part picker units metric hide 3 in Fasteners/Screws`, `… hide none`: what
  it hides in the group shown, when that changed.
- `Part picker standards europe hide 2 in Fasteners/Screws; hidden in all 4`:
  the same, and how many the two hide together, each once.
- `Part picker standards listed: europe, north_america, all`: the choices.
- `Part picker units both: they left out the part chosen`, `Part picker
  standards all: they left out the part chosen`: `reveal` above.

## Tests

- `app/tests/part_picker_data.cpp`: `unitsFilterTests` (the default by the
  units, the choice that wins over it, the hidden ones and the groups'
  numbers); `standardsFilterTests` (the same by the country, both filters
  together, the regions offered, the name of a size).
- `app/tests/cloud_library_data.cpp`: the components to come under a choice.
- `tools/ui-supplier-us-test.sh`: Insert from Library, the choice already
  shown picked in the open list, each choice of both, Show All, the choices
  after opening again; the region by the locale that the test sets.
- `tools/ui-tube-picker-test.sh`: the Build tab's picker, and a tube placed
  with Standards on Japan under its Japanese standard's name.
- `tools/ui-library-link-test.sh`: the link of an inch component to a Japanese
  standard.
- `tools/ui-library-card-test.sh`: Replace Component's window, the name of the
  size shown after another choice.
- `tools/ui-subscriber-library-test.sh`: the groups to come without a number.
- `tools/ui-library-units-look.sh <dir>`: the pictures for a reviewer.
