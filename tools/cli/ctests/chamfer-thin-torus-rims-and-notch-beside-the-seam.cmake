# SPDX-License-Identifier: MIT
# A thin half torus' rims and a notch's edge on its flat face chamfered, the
# notch on the outer rim 1e-5 clear of the torus' seam (mitcad#3757, port
# patch 3757, a stress corpus item): ok, one body of the OCCT lab's volume
# (tests/chamfer_thin_torus_rims_and_notch_beside_the_seam.json).
add_test(NAME cli.chamfer_thin_torus_rims_and_notch_beside_the_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_thin_torus_rims_and_notch_beside_the_seam.json")
set_tests_properties(cli.chamfer_thin_torus_rims_and_notch_beside_the_seam PROPERTIES TIMEOUT 300)
