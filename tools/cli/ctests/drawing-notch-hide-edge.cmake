# SPDX-License-Identifier: MIT
# The edge of a pocket where it leaves through a round, one closed curve, and
# Hide Edge on it through OCCT (mitcad#6952): nothing is picked where the
# rest of the round's circle would run in the view along its axis; from above
# the curve is picked as one closed edge, hidden in one view and still drawn
# in the other, also after the pocket has changed its size, and shown again;
# so is a straight edge of the block.
add_test(NAME cli.drawing_notch_hide_edge
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_notch_hide_edge.json")
