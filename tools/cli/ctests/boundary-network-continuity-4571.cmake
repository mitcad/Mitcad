# SPDX-License-Identifier: MIT
# Boundary Surface's Network meeting faces along its outer curves with G1
# and G2 (mitcad#4571, GitHub mitcad/Mitcad#1516) with the real kernel
# (tests/boundary_network_continuity_4571.json): a strip of two Blend Curves
# between two walls, the walls' edges G1 then G2 to their faces, and a
# strip whose crossing curves are sketch curves with the walls' faces
# picked; stitched, Continuity Analysis measures the strips' edges on the
# walls G1, then G2; a blend that is not curved as the wall where it leaves
# it is refused in words for G2; without continuity the strip is G0 there.
add_test(NAME cli.boundary_network_continuity_4571
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/boundary_network_continuity_4571.json")
