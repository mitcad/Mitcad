# SPDX-License-Identifier: MIT
# Measure on a hole's rim that is no circle (mitcad#6404) with the real
# kernel (tests/measure_rim_wall.json): the wall's diameter where a 6.2 mm
# hole leaves a ball and a 6 mm one a slanted plane, in a pair too; crossing
# holes' rim its length, true circles their circle; no Measurement of the
# rim's diameter, as the edge is no circle.
add_test(NAME cli.measure_rim_wall
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_rim_wall.json")
