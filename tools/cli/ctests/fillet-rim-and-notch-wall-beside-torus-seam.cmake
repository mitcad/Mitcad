# SPDX-License-Identifier: MIT
# A half torus' rims and the notch wall's edge on the torus rounded, the
# notch on the outer rim beside the torus' seam (mitcad#3484, port patch
# 3484): each body closed, about 61.17 taken away, as with the notch turned
# away from the seam.
add_test(NAME cli.fillet_rim_and_notch_wall_beside_torus_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_rim_and_notch_wall_beside_torus_seam.json")
set_tests_properties(cli.fillet_rim_and_notch_wall_beside_torus_seam PROPERTIES TIMEOUT 300)
