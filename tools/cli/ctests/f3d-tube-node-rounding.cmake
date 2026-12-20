# SPDX-License-Identifier: MIT
# The suppressed weighted rounding of the valleys where three tubes meet at
# a node coming in parametric with its definition (mitcad#5074;
# f3d-tube-node-rounding-test.cmake), the design found by its content id
# in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS, imported up to the item; while
# it fails it prints the construction's steps through the nodes, the
# rounding's tries with their seconds and the item's times, its inputs
# kept in its work folder; skipped without the design.
add_test(NAME cli.f3d_tube_node_rounding
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-tube-node-rounding"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-tube-node-rounding-test.cmake")
set_tests_properties(cli.f3d_tube_node_rounding PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d tube node rounding: skipped")
