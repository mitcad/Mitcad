# SPDX-License-Identifier: MIT
# Measure's pairs with sketch curves and points on the real kernel
# (mitcad#6968): what the selection card shows of two picks: two sketch
# lines, circles, points, a sketch line with a face and a vertex, the rims
# and walls of two parallel holes, two edges, an edge and a vertex, two
# vertices; a 3D sketch's line; a curve that is not there refused.
add_test(NAME cli.measure_sketch_picks_6968
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_sketch_picks_6968.json")
set_tests_properties(cli.measure_sketch_picks_6968 PROPERTIES TIMEOUT 100)
