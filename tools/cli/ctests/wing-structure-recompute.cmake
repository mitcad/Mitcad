# SPDX-License-Identifier: MIT
# The ticket's example of a Wing Structure edited (mitcad#7196) with the real
# kernel. tests/wing_structure_recompute.json, on the design cli.wing_structure
# saves: another root chord, spacing, tube, spar place, dihedral and tip
# airfoil give fifteen ribs with the openings where the members are now, the
# overrides stay on their ribs, expressions across the two features hold, and
# undo and redo go through it. tests/wing_structure_reopened.json: the same
# saved and opened, still following the wing, and an override whose rib is
# gone. The numbers are tools/wing-structure-reference.py's.
set(wing_structure_recomputed "${CMAKE_CURRENT_BINARY_DIR}/wing-structure-recomputed.mitcad")
add_test(NAME cli.wing_structure_recompute
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wing_structure_recompute.json"
          --open "${CMAKE_CURRENT_BINARY_DIR}/wing-structure.mitcad" --save "${wing_structure_recomputed}")
set_tests_properties(cli.wing_structure_recompute PROPERTIES TIMEOUT 100
  FIXTURES_REQUIRED cli_wing_structure FIXTURES_SETUP cli_wing_structure_recomputed)
add_test(NAME cli.wing_structure_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wing_structure_reopened.json"
          --open "${wing_structure_recomputed}")
set_tests_properties(cli.wing_structure_reopened PROPERTIES TIMEOUT 100
  FIXTURES_REQUIRED cli_wing_structure_recomputed)
