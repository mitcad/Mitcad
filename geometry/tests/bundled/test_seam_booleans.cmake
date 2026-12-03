# SPDX-License-Identifier: MIT
# Booleans whose tool touches a seam or a closing vertex (mitcad#3037, OCCT
# port patch 3037): a notch whose side runs along a torus's seam, a hole
# tangent inside a torus's outer edge at the seam's vertex, and a boss whose
# circle crosses a spline outline 1e-4 mm before its closing vertex; each
# gives what it gives with the seam turned away.
target_sources(test_geometry_booleans PRIVATE tests/test_seam_booleans.cpp)
add_test(NAME geometry.seam_booleans COMMAND test_geometry_booleans seam_booleans)
