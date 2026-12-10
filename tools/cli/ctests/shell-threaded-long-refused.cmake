# SPDX-License-Identifier: MIT
# Shell of a rod with a modelled thread of 480 turns whose shell would need
# the kernel's offset of the whole threaded body (a wall with an outside
# part, a move after the thread): refused in words at once instead of
# running for minutes (mitcad#3787, tests/shell_threaded_long_refused.json).
add_test(NAME cli.shell_threaded_long_refused
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_threaded_long_refused.json")
set_tests_properties(cli.shell_threaded_long_refused PROPERTIES TIMEOUT 120)
