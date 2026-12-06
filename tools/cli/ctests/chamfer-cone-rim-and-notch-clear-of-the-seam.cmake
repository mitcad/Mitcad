# SPDX-License-Identifier: MIT
# A cone frustum's top loop chamfered with a round notch in the rim 1e-4 and
# 0.1 clear of the cone's seam line (mitcad#3573, port patch 3433): one body
# each, of the exact mitred volume.
add_test(NAME cli.chamfer_cone_rim_and_notch_clear_of_the_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_cone_rim_and_notch_clear_of_the_seam.json")
set_tests_properties(cli.chamfer_cone_rim_and_notch_clear_of_the_seam PROPERTIES TIMEOUT 300)
