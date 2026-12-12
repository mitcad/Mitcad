# SPDX-License-Identifier: MIT
# Trim Walls to Bend corners of a flange on several edges (mitcad#4385),
# with the real kernel: a flange Inside on the four edges of a 100 x 100
# face of 2.5 mm sheet, each wall and its bend ending at the other bends'
# tangent lines with the corners open, with the analytic volume and Flat
# Pattern area; another Corner Gap and miter change nothing
# (tests/sheet_flange_trim_walls.json).
add_test(NAME cli.sheet_flange_trim_walls
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_trim_walls.json")
set_tests_properties(cli.sheet_flange_trim_walls PROPERTIES TIMEOUT 180)
