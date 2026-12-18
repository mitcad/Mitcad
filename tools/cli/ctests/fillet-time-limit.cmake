# SPDX-License-Identifier: MIT
# A gear's Fillet and Chamfer given up at the kernel's time limit
# (mitcad#5380, Wanted 3; the limit is mitcad#1917's): with every such kernel
# call waiting as one that does not return (MITCAD_TEST_KERNEL_HANG) and a
# limit of 1 s, a Fillet and a Chamfer of every edge of a spur gear's two
# side faces end with an error in words, the body as it was before them
# (tests/fillet_time_limit.json), rather than computing on.
add_test(NAME cli.fillet_time_limit
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_time_limit.json")
set_tests_properties(cli.fillet_time_limit PROPERTIES TIMEOUT 120
  ENVIRONMENT "MITCAD_TEST_KERNEL_HANG=60;MITCAD_KERNEL_TIME_LIMIT=1")
