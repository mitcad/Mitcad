# SPDX-License-Identifier: MIT
# The copper and silkscreen of an inserted circuit board with the real
# kernel (mitcad#3006): the reader's synthetic three-track board keeps all
# three tracks in its top copper (1.4990 mm²); a via drilled through a track
# running into it and a silkscreen line across it leaves the exact areas
# and one white silkscreen body. One ctest per part; the reported boards
# through their scripts below.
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
# The same archive's board without its zone fills (mitcad#3142): its copper,
# pads and silkscreen, unpacked into a folder of its own by its script;
# skipped without the private test files.
add_test(NAME core.board_layers.reported_board
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/board-layers-reported-board"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/board-layers-reported-board-test.cmake")
set_tests_properties(core.board_layers.reported_board PROPERTIES
  SKIP_REGULAR_EXPRESSION "board layers reported board: skipped" TIMEOUT 1800)
# The same board's stand-ins and its part left out of the bill of materials
# (mitcad#3193): inserted with the stand-ins off and on and with the parts
# left out of the BOM, a block written as that part's library model in a
# folder KISYS3DMOD names; skipped without the private test files.
add_test(NAME core.board_layers.reported_stand_ins
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/board-layers-reported-stand-ins"
          -DPART=reported_stand_ins
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/board-layers-reported-board-test.cmake")
set_tests_properties(core.board_layers.reported_stand_ins PROPERTIES
  SKIP_REGULAR_EXPRESSION "board layers reported board: skipped" TIMEOUT 1800)
