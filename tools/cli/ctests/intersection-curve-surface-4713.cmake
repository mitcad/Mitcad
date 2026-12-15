# SPDX-License-Identifier: MIT
# Intersection Curve of a surface body and a cylinder's wall with the real
# kernel (mitcad#4713, GitHub mitcad/Mitcad#1621): one open sketch line
# extruded 36 mm as a separate surface body, crossed with the wall of a
# 60 mm by 36 mm cylinder along Z, one arc of 60.6725 mm (a pipe along it
# has pi 1^2 times that volume), the surface body hidden afterwards
# (tests/intersection_curve_surface_4713.json).
add_test(NAME cli.intersection_curve_surface_4713
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/intersection_curve_surface_4713.json")
