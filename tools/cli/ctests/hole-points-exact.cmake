# SPDX-License-Identifier: MIT
# One Hole at several sketch points with the real kernel (mitcad#7526, cloud
# report #2648): each point's hole cuts what lies there (two thicknesses of
# one body, another component, nothing), from a Start Object, with the
# Affected components; a changed diameter, depth or extent changes them all.
add_test(NAME cli.hole_points_exact
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/hole_points_exact.json")
