# SPDX-License-Identifier: MIT
# The ticket's example of a Wing Structure (mitcad#7196) with the real
# kernel. tests/wing_structure.json: eleven ribs and two spars in a half of
# two panels, each rib's volume, center and faces, each opening's size and
# its clearance to the member, the members, their names and materials,
# against tools/wing-structure-reference.py; saved for
# cli.wing_structure_recompute (wing-structure-recompute.cmake).
set(wing_structure_design "${CMAKE_CURRENT_BINARY_DIR}/wing-structure.mitcad")
add_test(NAME cli.wing_structure
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wing_structure.json" --save "${wing_structure_design}")
set_tests_properties(cli.wing_structure PROPERTIES TIMEOUT 100 FIXTURES_SETUP cli_wing_structure)
