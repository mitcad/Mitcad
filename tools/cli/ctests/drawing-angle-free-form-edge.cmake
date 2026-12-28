# SPDX-License-Identifier: MIT
# An angle on a free-form edge drawn as a straight line through OCCT
# (mitcad#6832, GitHub mitcad/Mitcad#1965): a bent sheet's flange whose
# corners a projected Sheet Cut rounds, seen along its bend; the round's
# edge, an ellipse in the flange's plane, and the flat flange's edge make
# the angle between the flanges by clicks, with the Dimension tool's Type
# Angle and with its Auto; from above, where the edge is round, Type Angle
# picks nothing on it.
add_test(NAME cli.drawing_angle_free_form_edge
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_angle_free_form_edge.json")
