# SPDX-License-Identifier: MIT
# Discard History with Flatten of a component whose sheet metal body a Combine
# with Keep Tools cuts by parts placed inside (mitcad#7792): refused where one
# was moved after the Combine, else the sheet keeps its shape, and a sketch on
# its face and one on that face of a block joined with it each stay on theirs
# (mitcad#7837); without Flatten, sketches that name the sheet's face without a
# body stay on the sheet too (mitcad#7869). On the real kernel: the mock one
# loses the sheet metal at the cut.
add_test(NAME cli.flatten_sheet_cut_by_parts
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/flatten_sheet_cut_by_parts.json")
set_tests_properties(cli.flatten_sheet_cut_by_parts PROPERTIES TIMEOUT 100)
