# SPDX-License-Identifier: MIT
# Measured Parameter of Measure's rows of one face's boundary, a point's X,
# Y and Z and a pair's Δx, Δy and Δz (mitcad#6005, GitHub
# mitcad/Mitcad#1850) with the real kernel (tests/measured_parameter_6005.json):
# a box's top with a hole and a cylinder's wall with a cross hole, their
# Total boundary length, Outer and Inner as the measure query gives them;
# a hole's wall without holes all outer; a box corner's X, Y and Z and two
# corners' signed Δx, Δy and Δz following the box; two hole walls' Δx
# along their axis distance and their farthest points following the moved
# hole; the box suppressed fails the corner's feature and keeps its value.
add_test(NAME cli.measured_parameter_6005
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measured_parameter_6005.json")
