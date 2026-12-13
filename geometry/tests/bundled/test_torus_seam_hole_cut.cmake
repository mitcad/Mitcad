# SPDX-License-Identifier: MIT
# Holes cut into the flat face of half a thin torus through the torus's
# seam (mitcad#4518, port patch 4518): the Cut of each of two stress items'
# bodies is valid, with the faces and the volume it has with the seam turned
# away, and the hole near the rim open through the torus.
target_sources(test_geometry_booleans PRIVATE tests/test_torus_seam_hole_cut.cpp)
add_test(NAME geometry.torus_seam_hole_cut COMMAND test_geometry_booleans torus_seam_hole_cut)
