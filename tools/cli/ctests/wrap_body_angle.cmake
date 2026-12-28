# SPDX-License-Identifier: MIT
# Wrap Body, Bend By Angle (mitcad#5420, GitHub #1739) on the real kernel: a
# row of ten hexagonal tiles (sketch, Extrude, Rectangular Pattern joined)
# bent through 360 degrees into one valid closed ring at R = 200 / 2 pi, its
# end faces joined, and through 180 degrees into half a ring; the remark
# saying the radius. (The refusals of the angle: wrap_body_tests.)
add_test(NAME cli.wrap_body_angle COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wrap_body_angle.json")
set_tests_properties(cli.wrap_body_angle PROPERTIES TIMEOUT 600)
