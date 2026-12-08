# SPDX-License-Identifier: MIT
# A plate whose corner cuts are rounded to a full round, shelled 2 mm inside
# with Sharp joins and its four end faces open: one valid solid, hollow
# through every end (mitcad#3599, port patch 3599). The shell's steps are
# traced (MITCAD_SHELL_TRACE), so that a failure shows which step failed.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_full_round_ends_open.cpp)
add_test(NAME geometry.shell_full_round_ends_open COMMAND test_geometry_loft_shell shell_full_round_ends_open)
set_tests_properties(geometry.shell_full_round_ends_open PROPERTIES TIMEOUT 300 ENVIRONMENT "MITCAD_SHELL_TRACE=1")
