# SPDX-License-Identifier: MIT
# An angle on a circle seen edge on through OCCT (mitcad#6126, GitHub
# mitcad/Mitcad#1873): a Contour Flange's L with the corners of its bottom
# flange's end rounded, seen along its bend; the corner rounds' arc, drawn as
# a straight line at the flange's end, and the other flange's inner edge make
# a 90 degree angle by clicks, with the Dimension tool's Type Angle and with
# its Auto, and the angles stay when the rounds' radius is edited.
add_test(NAME cli.drawing_angle_edge_on_circle
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_angle_edge_on_circle.json")
