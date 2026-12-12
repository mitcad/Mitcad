# SPDX-License-Identifier: MIT
# Surface Loft between edges of two lugs (mitcad#4438, GitHub #1517):
# Reverse Edge Pairing meets the lugs' edges at their other ends (one valid
# face, its normal turning smoothly), refused for closed sections; Tangent
# to Face at a chain of edges leaves two blocks' tops and a post's round
# wall in their tangent planes, out of the face; a chain off the face's
# edges is refused in words.
target_sources(test_geometry_loft_shell PRIVATE tests/test_loft_edge_pairing.cpp)
add_test(NAME geometry.loft_edge_pairing COMMAND test_geometry_loft_shell loft_edge_pairing)
set_tests_properties(geometry.loft_edge_pairing PROPERTIES TIMEOUT 300)
