# SPDX-License-Identifier: MIT
# A loft from a circle to a slot, its faces tangent along the lines between
# them (mitcad#2141, mitcad#2143): shelled 2 mm inside with either end
# removed, Sharp and Round (valid single solids, the inner faces the wall from
# the outer ones); the ruled loft of the same sections the smooth one face by
# face.
target_sources(test_geometry_loft_shell PRIVATE tests/test_loft_circle_slot.cpp)
add_test(NAME geometry.loft_circle_slot COMMAND test_geometry_loft_shell loft_circle_slot)
set_tests_properties(geometry.loft_circle_slot PROPERTIES TIMEOUT 600)
