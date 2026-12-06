# SPDX-License-Identifier: MIT
# A cone frustum's top loop rounded with a round notch in the rim 1e-4 from
# the cone's seam line (mitcad#3433, port patch 3433): one valid body, the
# same volume as with the notch turned away from the seam.
add_test(NAME cli.fillet_cone_rim_beside_seam_sliver
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_cone_rim_beside_seam_sliver.json")
set_tests_properties(cli.fillet_cone_rim_beside_seam_sliver PROPERTIES TIMEOUT 300)
