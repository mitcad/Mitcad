# SPDX-License-Identifier: MIT
# A small half torus' rims and a notch's edge on its flat face rounded 0.084,
# the notch on the outer rim 1e-4 clear of the torus' seam, its edge wholly
# in the rim's rounded band (mitcad#3816, port patch 3816, two stress corpus
# items): ok, one body of the OCCT lab's volume, the notch's own rounding not
# built (tests/fillet_small_torus_rims_and_notch_edge_consumed_beside_the_seam.json).
add_test(NAME cli.fillet_small_torus_rims_and_notch_edge_consumed_beside_the_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_small_torus_rims_and_notch_edge_consumed_beside_the_seam.json")
set_tests_properties(cli.fillet_small_torus_rims_and_notch_edge_consumed_beside_the_seam PROPERTIES TIMEOUT 300)
