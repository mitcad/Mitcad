# SPDX-License-Identifier: MIT
# Convert to Sheet Metal across formed bends the body ends otherwise than
# straight between their tangent lines' ends, or a cut-out across splits
# (mitcad#4514, GitHub mitcad/Mitcad#1562), with the real kernel, on bodies
# MitCad folds itself: a bend whose end is a V with its kink on the bend
# line (tests/sheet_convert_formed_kinked_end.json, refused before as not
# the strip between its flat faces' edges), and a bend whose cylinders a
# window across both its lines splits into two pieces
# (tests/sheet_convert_formed_split.json, refused before as a closed loop of
# bends). Each converts from either side of the fixed panel to the body's
# volume with one bend, and its Flat Pattern is the blank.
add_test(NAME cli.sheet_convert_formed_kinked_end
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_kinked_end.json")
set_tests_properties(cli.sheet_convert_formed_kinked_end PROPERTIES TIMEOUT 300)
add_test(NAME cli.sheet_convert_formed_split
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_split.json")
set_tests_properties(cli.sheet_convert_formed_split PROPERTIES TIMEOUT 300)
