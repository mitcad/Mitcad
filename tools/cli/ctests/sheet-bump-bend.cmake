# SPDX-License-Identifier: MIT
# Bump Bending (mitcad#5823, GitHub mitcad/Mitcad#1830) on the geometry
# kernel: the reported 800 x 800 sheet with a 90 degree flange of 100 mm
# inside radius, its bend replaced by hits of a 2 mm tool (nine Manual,
# eight Automatic, nine with a 10 degree cap), the Flat Pattern's blank and
# pitch, the bend table, a drawing's bend notes and the DXF; edits of the
# tool, count, cap, thickness, K-factor and the flange, undo, suppression,
# the comparison lines and refusals; sketched profiles turning either way
# and along an ellipse (tests/sheet_bump_bend.json). Writes its DXF and CSV
# to its own working directory.
set(sheet_bump_bend "${CMAKE_CURRENT_BINARY_DIR}/sheet-bump-bend")
file(MAKE_DIRECTORY "${sheet_bump_bend}")
add_test(NAME cli.sheet_bump_bend
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_bump_bend.json"
          --save "${sheet_bump_bend}/sheet-bump-bend.mitcad" --force)
set_tests_properties(cli.sheet_bump_bend PROPERTIES TIMEOUT 300
  WORKING_DIRECTORY "${sheet_bump_bend}")
