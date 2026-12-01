# SPDX-License-Identifier: MIT
# One valley of a three-lobed body (three domed rods joined) rounded with 3
# up to the point where it runs into the third dome (GitHub #803,
# mitcad#2699), both edges picked with Tangent Chain off and the straight
# edge alone with it on: one valid closed solid, exactly the body the same
# rounding on two lobes gives with the third joined after, the third lobe
# kept whole, the other valleys sharp.
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_valley_into_dome.cpp)
add_test(NAME geometry.fillet_valley_into_dome COMMAND test_geometry_fillet_t_z fillet_valley_into_dome)
set_tests_properties(geometry.fillet_valley_into_dome PROPERTIES TIMEOUT 300)
