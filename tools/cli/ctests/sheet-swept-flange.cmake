# SPDX-License-Identifier: MIT
# Swept Flange (mitcad#6670, GitHub #1785) with the real kernel against
# blanks and bodies worked out apart from the model: along a straight edge,
# round the outside and the inside of an arc, and along the reported stepped
# edge, each of its two radii and two K-factors varied on its own; cuts, a
# rounded and a bevelled corner on it through Unfold, Refold and edits, its
# Flat Pattern and its Drawing view alike; saved and opened again.
foreach(kind IN ITEMS straight curved stepped)
  add_test(NAME cli.sheet_swept_flange_${kind}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_swept_flange_${kind}.json")
endforeach()
set(swept_flange_edits_file "${CMAKE_CURRENT_BINARY_DIR}/sheet_swept_flange_edits.mitcad")
add_test(NAME cli.sheet_swept_flange_edits
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_swept_flange_edits.json"
          --save "${swept_flange_edits_file}")
set_tests_properties(cli.sheet_swept_flange_edits PROPERTIES
  FIXTURES_SETUP cli_sheet_swept_flange_edits)
add_test(NAME cli.sheet_swept_flange_edits_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_swept_flange_edits_reopen.json"
          --open "${swept_flange_edits_file}")
set_tests_properties(cli.sheet_swept_flange_edits_reopen PROPERTIES
  FIXTURES_REQUIRED cli_sheet_swept_flange_edits)
