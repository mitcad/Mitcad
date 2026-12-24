# SPDX-License-Identifier: MIT
# Holes of one sketch on XY started on the top faces of two boxes of
# different heights with the real kernel (mitcad#6134, cloud report #2348):
# one Hole per box, each blind to its depth from its box's top face; a
# point moved in the sketch moves its hole, and a box made higher takes its
# holes' starts with it.
add_test(NAME cli.hole_start_object
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/hole_start_object.json")
