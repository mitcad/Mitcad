<!-- SPDX-License-Identifier: MIT -->
# Library groups: a library got stays in MitCad Cloud's curated groups (mitcad#6930)

A Community component not on this computer is listed in the group the
curators gave it. Once its library was got, its tile took the groups of the
library's own manifest: where the two differ, the component changed its place
in the tree, and a library could be in two places at once.

- **One place decides** (`Placement::component_groups`,
  `core/vcs/src/library/placement.rs`): the `groups` of `library_search`,
  `library_show` and `library_build_candidates`, which Insert from Library,
  the component pickers of Build and Replace Component and the group picker
  of the Library Manager read. Each category of a component goes by its path
  in the manifest to its curated group; one that the placement lacks keeps
  the manifest's path.
- **The placement** (MitCad Cloud's `library_placement`) is kept in the
  library cache beside the library's clone (`mitcad-placement.json`), so the
  tree is the same offline and with MitCad Cloud off. A library that is not
  MitCad Cloud's has none.
- **Read** with a library's version as it is got (`community_library_fetch`,
  `placed`), once per window with the catalog
  (`LibraryBrowser::askPlacements`), and again with **Update**. When one
  changed, `showPlacements` lists the tiles anew: the component selected
  stays with the version, the size and the options chosen for it. A reading
  that failed is only logged.
- **Counts**: an installed component counts in the groups of all its
  categories, as the service counts it, and once
  (`CommunityCatalogue::toCome`, `Component::otherGroupPaths`). A catalog
  card names the home group alone, so a component that is not on this
  computer joins another of its groups when that group's page has come
  (`CommunityCatalogue::take`).
- **Stars and the group shown** follow a group that moved, by the groups'
  `former_paths` (`cloudlibrary::movedGroups`, `PartFavourites::moveGroups`,
  `LibraryBrowser::followMovedGroups`), unless a library on this computer
  still has a group at the old place. Without that field the star of a group
  that is gone stays stored and is not shown; the group shown then goes with
  the component selected.

Logs: `Library browser: the groups of <library> changed`, `Library browser:
groups of <library> not read: <words>`, `Library browser group <old> moved to
<new>` (the groups' keys).

Tests: `core/cloud/src/tests/library_groups_6930.rs`; the unit tests
`cloud_library_data` (the moved groups, the counts with some of a library's
components on this computer) and `part_picker_data` (the stars); and
`ui-community-library` (the Hex bolt got in the group it was selected in; the
group moved again, its star and the group shown with it), with the stand-in's
`/fake/library-group-move`.
