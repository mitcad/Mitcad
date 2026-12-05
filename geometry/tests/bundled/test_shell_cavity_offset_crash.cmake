# SPDX-License-Identifier: MIT
# A crash inside one of the cavity's offsets (asked for with
# MITCAD_TEST_OCCT_CRASH, which also crashes the kernel's offset of the shell)
# is that offset failing: the cavity takes the roundings no wider than the
# wall away and builds the wall (mitcad#2968).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_cavity_offset_crash.cpp)
if(NOT WIN32)
  add_test(NAME geometry.shell_cavity_offset_crash COMMAND test_geometry_loft_shell shell_cavity_offset_crash)
  set_tests_properties(geometry.shell_cavity_offset_crash PROPERTIES TIMEOUT 300
    ENVIRONMENT "MITCAD_TEST_OCCT_CRASH=shell and cavity offsets")
endif()
