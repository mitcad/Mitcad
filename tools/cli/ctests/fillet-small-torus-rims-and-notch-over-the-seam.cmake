# SPDX-License-Identifier: MIT
# A small half torus' rims and a notch's edge on its flat face rounded, the
# notch on the outer rim 1e-5 over the torus' seam, a hole on the centre
# circle at the seam (mitcad#3788, port patch 3788, a stress corpus item): ok,
# one body of the OCCT lab's volume
# (tests/fillet_small_torus_rims_and_notch_over_the_seam.json).
add_test(NAME cli.fillet_small_torus_rims_and_notch_over_the_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_small_torus_rims_and_notch_over_the_seam.json")
set_tests_properties(cli.fillet_small_torus_rims_and_notch_over_the_seam PROPERTIES TIMEOUT 300)
