# SPDX-License-Identifier: MIT
# A crash inside the geometry kernel's offset of sketch profiles (asked for
# with MITCAD_TEST_OCCT_CRASH) is the profile offset's error, and the
# process goes on (mitcad#4364).
target_sources(test_geometry_base PRIVATE tests/test_profile_offset_crash.cpp)
if(NOT WIN32)
  add_test(NAME geometry.profile_offset_crash COMMAND test_geometry_base profile_offset_crash)
  set_tests_properties(geometry.profile_offset_crash PROPERTIES TIMEOUT 120
    ENVIRONMENT "MITCAD_TEST_OCCT_CRASH=profile offset")
endif()
