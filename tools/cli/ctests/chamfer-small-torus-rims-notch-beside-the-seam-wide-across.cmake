# SPDX-License-Identifier: MIT
# A small half torus' rims and a notch's edge on its flat face chamfered
# wider across the flat face than down the torus, the notch 2e-5 clear of
# the torus' seam (mitcad#3784, port patch 3784, a stress corpus item): ok,
# one body of the OCCT lab's volume
# (tests/chamfer_small_torus_rims_notch_beside_the_seam_wide_across.json).
add_test(NAME cli.chamfer_small_torus_rims_notch_beside_the_seam_wide_across
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_small_torus_rims_notch_beside_the_seam_wide_across.json")
set_tests_properties(cli.chamfer_small_torus_rims_notch_beside_the_seam_wide_across PROPERTIES TIMEOUT 300)
