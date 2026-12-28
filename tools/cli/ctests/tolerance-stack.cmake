# SPDX-License-Identifier: MIT
# A tolerance stack (mitcad#7237) with the real kernel
# (tests/tolerance_stack.json): two bearings, a spacer and a retaining ring
# in a housing, their faces, edges, an annotation and typed values against
# the measured gap of 0.3 mm; worst case -0.1 to 0.7, statistical and
# simulated 0.1 to 0.5; a deeper housing followed; a chain without the ring
# passed by no method; a direction across the chain refused.
add_test(NAME cli.tolerance_stack
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/tolerance_stack.json")
