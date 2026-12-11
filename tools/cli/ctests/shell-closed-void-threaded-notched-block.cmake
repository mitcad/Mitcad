# SPDX-License-Identifier: MIT
# A closed Shell 1.2 inside of a block with pads, a modelled M6x1 thread in
# a hole, eight small holes (two biting into pads) and a notch 0.00001 from
# a corner (mitcad#2968, the CAD acid tests' acid-3 shell stage): one body,
# the block less the cavity with every cut grown by the wall
# (tests/shell_closed_void_threaded_notched_block.json).
add_test(NAME cli.shell_closed_void_threaded_notched_block
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_closed_void_threaded_notched_block.json")
set_tests_properties(cli.shell_closed_void_threaded_notched_block PROPERTIES TIMEOUT 600)
