# SPDX-License-Identifier: MIT
# Bump Bending's reliefs (mitcad#6029) on the geometry kernel: a 100 mm
# bend on 700 mm of an 800 mm sheet's edge, its rectangular bend relief
# 2 x 3, replaced by nine hits of a 2 mm tool. At Edge the old notches are
# filled in and no relief is cut beside the hits; set 100 mm into the sheet
# the relief slots start 3 mm behind the first hit (the flat pattern's
# area, its DXF's bend lines and length; Automatic's eight hits; the
# flange's own relief) (tests/sheet_bump_bend_reliefs.json). A bend that
# meets another flange's bend at a relieved corner is replaced too
# (tests/sheet_bump_bend_corner.json). Each writes its DXF to its own
# working directory.
set(sheet_bump_bend_reliefs "${CMAKE_CURRENT_BINARY_DIR}/sheet-bump-bend-reliefs")
file(MAKE_DIRECTORY "${sheet_bump_bend_reliefs}")
add_test(NAME cli.sheet_bump_bend_reliefs
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_bump_bend_reliefs.json")
set_tests_properties(cli.sheet_bump_bend_reliefs PROPERTIES TIMEOUT 300
  WORKING_DIRECTORY "${sheet_bump_bend_reliefs}")
add_test(NAME cli.sheet_bump_bend_corner
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_bump_bend_corner.json")
set_tests_properties(cli.sheet_bump_bend_corner PROPERTIES TIMEOUT 300
  WORKING_DIRECTORY "${sheet_bump_bend_reliefs}")
