# SPDX-License-Identifier: MIT
# A cone's top loop chamfered with a round notch over the end of the cone's
# seam line (mitcad#3470, port patch 3470, a stress corpus item): the rim and
# the notch's edge chamfered 2 across the top and 1 down, ok, one body of the
# exact mitred volume (tests/chamfer_cone_rim_and_notch_beside_the_seam.json).
add_test(NAME cli.chamfer_cone_rim_and_notch_beside_the_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_cone_rim_and_notch_beside_the_seam.json")
set_tests_properties(cli.chamfer_cone_rim_and_notch_beside_the_seam PROPERTIES TIMEOUT 300)
