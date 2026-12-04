# SPDX-License-Identifier: MIT
# Split Body's Separate Pieces (mitcad#3208): a STEP part of a cube and an
# unnamed sheet imported as one body, the cube, the sheet or both kept by a
# face of each (the body's id, place, colour and painted face kept, Undo and
# a reopened design); a body of two solids, either kept by a face of it. One
# ctest per part; the STEP files go to the build directory.
target_sources(test_core_bridge PRIVATE tests/test_keep_pieces.cpp)
target_link_libraries(test_core_bridge PRIVATE mitcad_geometry_io)
foreach(part IN ITEMS mixed grouped)
  add_test(NAME core.keep_pieces.${part}
           COMMAND test_core_bridge keep_pieces ${part} "${CMAKE_CURRENT_BINARY_DIR}/keep-pieces-files/${part}")
  set_tests_properties(core.keep_pieces.${part} PROPERTIES TIMEOUT 300)
endforeach()
