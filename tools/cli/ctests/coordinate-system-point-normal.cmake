# SPDX-License-Identifier: MIT
# A plane through a point with a direction as its normal (mitcad#3955,
# GitHub mitcad/Mitcad#1357): on a block's straight top edge, Plane Normal
# to Path at Point goes through a point whose projection falls on the edge
# and stays at the edge's end for one whose projection falls beyond it
# (Reverse Normal turns only the normal); Coordinate System with Origin
# the point and Z Axis the edge, a sketch line or a construction axis
# (Offset 0 mm, X Axis empty) has its plane through the point with that
# normal in each case and hosts a sketch (a square extruded on it).
add_test(NAME cli.coordinate_system_point_normal
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/coordinate_system_point_normal.json")
