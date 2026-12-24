# SPDX-License-Identifier: MIT
# An error the geometry kernel raises while a built shell's wall is measured
# (mitcad#6268), raised on request with MITCAD_TEST_OCCT_REFUSES: for the
# notes alone the wall stays, with a note; in a check that decides about the
# wall the refusal names that check.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_measuring_raises.cpp)
add_test(NAME geometry.shell_measuring_raises COMMAND test_geometry_loft_shell shell_measuring_raises)
set_tests_properties(geometry.shell_measuring_raises PROPERTIES TIMEOUT 300)
