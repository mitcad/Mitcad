# SPDX-License-Identifier: MIT
# Diagonal corners of a flange on several edges (mitcad#3520), with the real
# kernel: the reported tray's case, a flange Inside on the four edges of a
# 100 x 100 face of 2.5 mm sheet with a Corner Gap of 0.2, its walls ending
# square half the gap off the corners' bisecting planes and its bends on the
# straight line from the face's corner to the wall's end, with the analytic
# volume and Flat Pattern area; a Corner Gap of 0 refused in words
# (tests/sheet_flange_diagonal.json).
add_test(NAME cli.sheet_flange_diagonal
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_diagonal.json")
set_tests_properties(cli.sheet_flange_diagonal PROPERTIES TIMEOUT 180)
