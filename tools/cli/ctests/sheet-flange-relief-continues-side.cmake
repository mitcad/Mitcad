# SPDX-License-Identifier: MIT
# A flange whose edge ends at the inner corner of an L-shaped notch, its bend
# relief inside the span there, with the real kernel (mitcad#3877): the
# relief's side on the line of the notch's side is one side of the panel
# with it, the panel's outline 8 edges, not 9
# (tests/sheet_flange_relief_continues_side.json).
add_test(NAME cli.sheet_flange_relief_continues_side
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_relief_continues_side.json")
set_tests_properties(cli.sheet_flange_relief_continues_side PROPERTIES TIMEOUT 180)
