# SPDX-License-Identifier: MIT
# The Symbol Library from the command line (mitcad#6225) on the real kernel:
# the MitCad set searched, a symbol placed in a drawing and in a sketch, a
# sketch's line kept in This Design, found and placed, and two refusals.
# My Library is an empty folder of the test's own.
add_test(NAME cli.symbol_library COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/symbol_library.json")
set_tests_properties(cli.symbol_library PROPERTIES TIMEOUT 60
  ENVIRONMENT "MITCAD_PRINT_LIBRARY_DIR=${CMAKE_CURRENT_BINARY_DIR}/symbol_library-my")
