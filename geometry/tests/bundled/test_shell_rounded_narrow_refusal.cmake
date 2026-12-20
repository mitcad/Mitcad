# SPDX-License-Identifier: MIT
# A Rounded shell refused with no face painted, where a face narrower than
# the wall meets an inside edge (a plate's top left as a ring 1.5 wide round
# a block joined on it, a 2 mm wall), paints that face and says why in words;
# Sharp's refusal stays as it was (mitcad#5367). The kernel's offset and the
# cavity are refused on purpose with MITCAD_TEST_OCCT_REFUSES.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounded_narrow_refusal.cpp)
add_test(NAME geometry.shell_rounded_narrow_refusal COMMAND test_geometry_loft_shell shell_rounded_narrow_refusal)
set_tests_properties(geometry.shell_rounded_narrow_refusal PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_TEST_OCCT_REFUSES=shell")
