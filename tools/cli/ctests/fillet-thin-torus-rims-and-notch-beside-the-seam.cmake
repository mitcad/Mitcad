# SPDX-License-Identifier: MIT
# A thin half torus' rims and a notch's edge on its flat face rounded, the
# notch on the outer rim 1e-5 clear of the torus' seam, a sphere joined at
# the seam (mitcad#3788, port patch 3788, a stress corpus item): ok, one body
# of the OCCT lab's volume (tests/fillet_thin_torus_rims_and_notch_beside_the_seam.json).
add_test(NAME cli.fillet_thin_torus_rims_and_notch_beside_the_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_thin_torus_rims_and_notch_beside_the_seam.json")
set_tests_properties(cli.fillet_thin_torus_rims_and_notch_beside_the_seam PROPERTIES TIMEOUT 300)
