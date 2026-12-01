# SPDX-License-Identifier: MIT
# A domed lobe's copies of a circular pattern that joins nothing, placed by
# a location on the lobe's faces, shelled 2 mm inside with the flat end
# open, Sharp and Rounded (mitcad#2751, port patch 2751): each wall as the
# lobe's own, of the exact volume.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_pattern_copy.cpp)
add_test(NAME geometry.shell_pattern_copy COMMAND test_geometry_loft_shell shell_pattern_copy)
set_tests_properties(geometry.shell_pattern_copy PROPERTIES TIMEOUT 300)
