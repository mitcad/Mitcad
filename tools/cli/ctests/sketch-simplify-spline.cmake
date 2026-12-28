# SPDX-License-Identifier: MIT
# Simplify Spline (mitcad#5550, GitHub #1373): collinear fit points removed
# within the tolerance, a dimensioned point kept and then removed with its
# dimension when Keep Constrained Points is off, Undo and Redo, a spline
# with nothing to remove left unchanged with no undo step, and the refusals
# (tests/sketch_simplify_spline.json).
add_test(NAME cli.sketch_simplify_spline
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_simplify_spline.json")
