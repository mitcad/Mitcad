# SPDX-License-Identifier: MIT
# A sheet that is one face outside any shell encloses nothing: no volume, its
# area's centre (mitcad#3912).
target_sources(test_geometry_surfaces PRIVATE tests/test_free_face_sheet_properties.cpp)
add_test(NAME geometry.free_face_sheet_properties COMMAND test_geometry_surfaces free_face_sheet_properties)
set_tests_properties(geometry.free_face_sheet_properties PROPERTIES TIMEOUT 120)
