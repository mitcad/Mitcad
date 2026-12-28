# SPDX-License-Identifier: MIT
# Lofts of thin curved strips on tilted planes (mitcad#7369, GitHub
# mitcad/Mitcad#2037), whose centres lie beside them: matched corner to
# corner with as many edges each, a rim split where it runs on smoothly, and
# an end of two segments; solid, surface, ruled and through curves; and the
# refusal of profiles that cannot be matched.
target_sources(test_geometry_surfaces PRIVATE tests/test_loft_strips.cpp)
add_test(NAME geometry.loft_strips COMMAND test_geometry_surfaces loft_strips)
set_tests_properties(geometry.loft_strips PROPERTIES TIMEOUT 100)
