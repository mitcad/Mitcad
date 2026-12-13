# SPDX-License-Identifier: MIT
# The top's outer loop of a block rounded 0.5 where a notch lies 0.00001
# from a corner, the loop's piece between them 0.00001 long (mitcad#4371:
# the CAD acid tests' acid-3 rounding stage without its pads, holes and
# shell): the loop rounds whole, not an invalid shape
# (tests/fillet_loop_round_notch_beside_corner.json).
add_test(NAME cli.fillet_loop_round_notch_beside_corner
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_loop_round_notch_beside_corner.json")
