# SPDX-License-Identifier: MIT
# The top's outer loop rounded 0.5 on the closed Shell 1.2 inside of the
# block with pads, a modelled M6x1 thread, eight small holes and a notch
# 0.00001 from a corner (mitcad#4371, the CAD acid tests' acid-3 rounding
# stage): one body, 15.0035 mm3 less than the shell
# (tests/fillet_shelled_threaded_notched_block.json).
add_test(NAME cli.fillet_shelled_threaded_notched_block
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_shelled_threaded_notched_block.json")
set_tests_properties(cli.fillet_shelled_threaded_notched_block PROPERTIES TIMEOUT 600)
