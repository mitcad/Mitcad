# SPDX-License-Identifier: MIT
# Wing (mitcad#6185) with the real kernel. tests/wing.json: the swept,
# tapered and twisted 800 mm panel, its volume, its root, middle and tip
# sections through independently computed points (tools/wing-reference.py),
# a hole in its tip and a plane on its root kept through new chords,
# profiles and twists, and what makes no wing refused in words; saved and
# opened again (tests/wing_reopened.json). tests/wing_operations.json: a
# constant panel against a straight extrusion, new body, join, cut and
# intersect, the other hand, sharp and custom trailing edges, placed by at.
set(wing_design "${CMAKE_CURRENT_BINARY_DIR}/wing.mitcad")
add_test(NAME cli.wing
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wing.json" --save "${wing_design}")
set_tests_properties(cli.wing PROPERTIES TIMEOUT 100 FIXTURES_SETUP cli_wing)
add_test(NAME cli.wing_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wing_reopened.json" --open "${wing_design}")
set_tests_properties(cli.wing_reopened PROPERTIES TIMEOUT 100 FIXTURES_REQUIRED cli_wing)
add_test(NAME cli.wing_operations
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wing_operations.json")
set_tests_properties(cli.wing_operations PROPERTIES TIMEOUT 100)
