# SPDX-License-Identifier: MIT
# A crash inside the geometry kernel's offset of a shell (asked for with
# MITCAD_TEST_OCCT_CRASH) is its failure: the shell goes on to the cavity
# and builds the wall (mitcad#2968).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_offset_crash.cpp)
if(NOT WIN32)
  add_test(NAME geometry.shell_offset_crash COMMAND test_geometry_loft_shell shell_offset_crash)
  set_tests_properties(geometry.shell_offset_crash PROPERTIES TIMEOUT 300
    ENVIRONMENT "MITCAD_TEST_OCCT_CRASH=shell offset")
endif()
