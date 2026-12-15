# SPDX-License-Identifier: MIT
# The Sharp shell's refusal where the cavity left a small part solid and the
# inward offset of the rest fails (mitcad#4550, run by mitcad#4884): a frustum
# with a dome on its top, the offsets crashed on purpose with
# MITCAD_TEST_OCCT_CRASH; the refusal names the parts left solid and how the
# offset failed, and nothing is built.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_left_solid_refusal.cpp)
if(NOT WIN32)
  add_test(NAME geometry.shell_left_solid_refusal COMMAND test_geometry_loft_shell shell_left_solid_refusal)
  set_tests_properties(geometry.shell_left_solid_refusal PROPERTIES TIMEOUT 300
    ENVIRONMENT "MITCAD_TEST_OCCT_CRASH=shell and cavity offsets")
endif()
