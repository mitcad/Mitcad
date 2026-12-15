# SPDX-License-Identifier: MIT
# The reporter's design of GitHub mitcad/Mitcad#1647 (mitcad#4949), under
# MITCAD_MITCAD_REPORTED in github-1647/: Router Edge's roundover along the
# top edges of an L with an inside corner, as saved (four edges, one ending
# at the inside corner) and with all six top edges: every edge picked keeps
# the profile all along (its top edge gone), the runs' and the bit's turn's
# faces are in the body, without a message
# (router-edge-inside-corner-reported-test.cmake; skipped without the
# design; the synthetic cases are cli.router_edge_inside_corners).
add_test(NAME cli.router_edge_inside_corner_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/router-edge-inside-corner-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/router-edge-inside-corner-reported-test.cmake")
set_tests_properties(cli.router_edge_inside_corner_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "router edge inside corner reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.router_edge_inside_corner_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
