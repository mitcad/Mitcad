# SPDX-License-Identifier: MIT
# A Rigid Joint on a hole's rim keeps its hole when the board is widened
# (mitcad#3600, GitHub mitcad/Mitcad#1223), a board of the same design: a
# fixed hole and one dimensioned from the side that moves, the joints'
# frames at the holes' centres before and after; a hole taken away fails its
# joint (tests/joint_hole_widened_board.json). The linked board is
# ctests/link-hole-widened-board.cmake.
add_test(NAME cli.joint_hole_widened_board
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/joint_hole_widened_board.json")
set_tests_properties(cli.joint_hole_widened_board PROPERTIES TIMEOUT 120)
