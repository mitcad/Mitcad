# SPDX-License-Identifier: MIT
# A Flat Pattern view's Flip through OCCT (mitcad#4696): two views of the
# same blank with an up and a down bend, one flipped, each seen from its own
# side at the same time; bend-line pens, notes and Bend Table directions
# swapped between them, the bends' numbers and radii kept with their bends,
# a dimension on a bend line kept, the bend notes off hiding only the notes,
# the body's Seen From followed by the view that is not flipped; and the
# exported SVG with each view's notes (drawing-flat-pattern-flip-test.cmake).
add_test(NAME cli.drawing_flat_pattern_flip
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_flat_pattern_flip.json"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drawing-flat-pattern-flip"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-flat-pattern-flip-test.cmake")
set_tests_properties(cli.drawing_flat_pattern_flip PROPERTIES TIMEOUT 300)
