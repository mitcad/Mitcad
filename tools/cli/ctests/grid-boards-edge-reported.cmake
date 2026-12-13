# SPDX-License-Identifier: MIT
# Grid boards placed edge to edge on the reporter's own boards (mitcad#3997),
# the designs under MITCAD_MITCAD_REPORTED in opengrid/: a 10 x 2 board
# 13.8 mm thick as the target, the library's 3 x 2 boards of 4 mm and
# 6.8 mm placed beside it by their edge frames, on the clicked cell, fronts
# flush, and the board on its right edge following its columns
# (grid-boards-edge-reported-test.cmake; skipped without the designs).
add_test(NAME cli.grid_boards_edge_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/grid-boards-edge-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/grid-boards-edge-reported-test.cmake")
set_tests_properties(cli.grid_boards_edge_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "grid boards edge reported: skipped" TIMEOUT 900)
if(WIN32)
  set_property(TEST cli.grid_boards_edge_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
