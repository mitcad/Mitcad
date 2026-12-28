# SPDX-License-Identifier: MIT
# Boundary Surface through chains of tangent curves (mitcad#5969, GitHub
# mitcad/Mitcad#1847) with the real kernel
# (tests/boundary_network_tangent_chains_5969.json): a network whose curves
# one way are a line, an arc and a line each offsets by 0.01 and 2 mm and
# thickens by 2 mm, and a one-way Boundary Surface through the same chains
# offsets. The thickened solid's shell is geometry.boundary_tangent_chains'.
add_test(NAME cli.boundary_network_tangent_chains_5969
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/boundary_network_tangent_chains_5969.json")

