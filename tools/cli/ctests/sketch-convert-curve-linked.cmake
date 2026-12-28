# SPDX-License-Identifier: MIT
# Linked Convert to Curve and Edit Convert to Curve (mitcad#4153): the
# record of a linked conversion on the reporter's fully constrained fixture,
# a changed length that the spline follows, Edit Convert to Curve's
# tolerance with Undo and Redo, and refusals
# (tests/sketch_convert_curve_linked.json).
add_test(NAME cli.sketch_convert_curve_linked
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_convert_curve_linked.json")
