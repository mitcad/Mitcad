# SPDX-License-Identifier: MIT
# Router Edge at inside corners with the real kernel (mitcad#4949, GitHub
# mitcad/Mitcad#1647; tests/router_edge_inside_corners.json): blocks whose
# tops have one inside corner, the profile along their top edges. An L
# (its corner turning 56 degrees) with four edges, one ending at the inside
# corner, and with all six, there with a roundover, cove, ogee, bead,
# chamfer and straight bit; an obtuse (30 degrees) and an acute (135
# degrees) inside corner with all six. Every run's and the bit's turn's
# faces are in the body and every edge picked loses its top edge, but at
# the acute corner, out of the bit's reach, where a peak up to the face is
# left beside it.
add_test(NAME cli.router_edge_inside_corners
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/router_edge_inside_corners.json")
