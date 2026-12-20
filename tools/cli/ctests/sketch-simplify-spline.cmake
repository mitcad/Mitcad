# SPDX-License-Identifier: MIT
# Simplify Spline (mitcad#5550, GitHub #1373): collinear fit points removed
# within the tolerance, a dimensioned point kept and then removed with its
# dimension when Keep Constrained Points is off, Undo and Redo, a spline
# with nothing to remove left unchanged with no undo step, and the
# refusals (tests/sketch_simplify_spline.json); the design saved and opened
# again keeps the simplified spline (tests/sketch_simplify_spline_reopened.json).
set(simplify_spline "${CMAKE_CURRENT_BINARY_DIR}/sketch-simplify-spline.mitcad")
add_test(NAME cli.sketch_simplify_spline
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_simplify_spline.json"
          --save "${simplify_spline}")
set_tests_properties(cli.sketch_simplify_spline PROPERTIES FIXTURES_SETUP cli_simplify_spline)
add_test(NAME cli.sketch_simplify_spline_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_simplify_spline_reopened.json"
          --open "${simplify_spline}")
set_tests_properties(cli.sketch_simplify_spline_reopened PROPERTIES
  FIXTURES_REQUIRED cli_simplify_spline)
