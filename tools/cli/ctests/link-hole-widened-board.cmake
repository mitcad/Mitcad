# SPDX-License-Identifier: MIT
# Update Link keeps a joint on the rim of a hole of a linked board that was
# widened (mitcad#3600, GitHub mitcad/Mitcad#1223,
# link-hole-widened-board-test.py): a board linked into a new design, pegs
# joined rigidly to the rims of a hole that stays and of a hole dimensioned
# from the side that moves; after the board is widened and Update Link,
# both joints hold at the holes' centres, while a joint on one of two holes
# of the same size that both moved, and one on a hole taken away, stay
# marked broken and do not hold.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.link_hole_widened_board
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/link-hole-widened-board-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/link-hole-widened-board")
  set_tests_properties(cli.link_hole_widened_board PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
