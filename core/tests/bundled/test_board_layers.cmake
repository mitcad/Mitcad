# SPDX-License-Identifier: MIT
# The copper and silkscreen of an inserted circuit board with the real
# kernel (mitcad#3006): the reader's synthetic three-track board keeps all
# three tracks in its top copper (1.4990 mm²); a via drilled through a track
# running into it and a silkscreen line across it leaves the exact areas
# and one white silkscreen body. One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_board_layers.cpp)
foreach(part IN ITEMS arc_joint drilled)
  add_test(NAME core.board_layers.${part} COMMAND test_core_bridge board_layers ${part})
  set_tests_properties(core.board_layers.${part} PROPERTIES TIMEOUT 300)
endforeach()
# The reported board of GitHub #1016 (mitcad#3009): its ground pours, zone
# fills with holes joined by cuts, in its copper with their clearances, no
# layer left out (skipped without `github-940/` under MITCAD_MITCAD_REPORTED).
add_test(NAME core.board_layers.reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/board-layers-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/board-layers-reported-test.cmake")
set_tests_properties(core.board_layers.reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "board layers reported: skipped" TIMEOUT 1800)
