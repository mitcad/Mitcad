# SPDX-License-Identifier: MIT
# A Snap Fit whose catch does not reach into its mating face is refused and
# changes no body (mitcad#8061), by exact volumes (tests/snap_fit_8061.json):
# the reported wall far from the catch, gaps round the catch's depth, a
# clearance and a window through the wall, the face's edges, a flipped hook,
# and walls that lean and turn.
add_test(NAME cli.snap_fit_8061
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/snap_fit_8061.json")
set_tests_properties(cli.snap_fit_8061 PROPERTIES TIMEOUT 100)
