# SPDX-License-Identifier: MIT
# Open and Flat hems on edges of one face that meet at a corner (mitcad#7348,
# mitcad#7481), with the real kernel: in one Hem and beside one that is there,
# At Edge and Tangent to Side, on two edges and on all four: the volumes worked
# out by hand, unfolded and refolded, and the Flat Patterns' areas
# (tests/sheet_hems_meet.json).
add_test(NAME cli.sheet_hems_meet
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_hems_meet.json")
set_tests_properties(cli.sheet_hems_meet PROPERTIES TIMEOUT 180)
