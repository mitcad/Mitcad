# SPDX-License-Identifier: MIT
# Boundary Surface leaving a mirror plane at right angles (mitcad#6981,
# GitHub mitcad/Mitcad#1961) with the real kernel
# (tests/boundary_normal_plane_6981.json): the report's two splines, the
# surface through them mirrored across XZ and stitched to its image. Plain,
# the seam is a crease; with normal_to XZ, G1 and G2, it is smooth, as
# Continuity Analysis measures. A loop filled square to XZ likewise. The
# report's to_face with a plane stays refused, a curve off its plane is
# refused in words.
add_test(NAME cli.boundary_normal_plane_6981
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/boundary_normal_plane_6981.json")
