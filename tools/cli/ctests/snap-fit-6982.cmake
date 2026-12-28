# SPDX-License-Identifier: MIT
# The Snap Fit's options with the kernel (mitcad#6982), by exact volumes and
# faces (tests/snap_fit_6982.json): square to a wall at 30 degrees to X,
# flipped, on the other side and both; on a round wall and inside a tube
# with the foot on the wall everywhere, and as before without it; three
# windows in a mating body with the rule's clearance, one with its own and
# one through the wall; the warning for an arm thinner than the rule's
# walls.
add_test(NAME cli.snap_fit_6982
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/snap_fit_6982.json")
set_tests_properties(cli.snap_fit_6982 PROPERTIES TIMEOUT 100)
