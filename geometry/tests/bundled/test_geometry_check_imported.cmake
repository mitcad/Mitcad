# SPDX-License-Identifier: MIT
# Check Geometry on an imported surface model of OCCT's test data
# (mitcad#3307, MITCAD_OCCT_TEST_DATA; exit 77, skipped, without it): its
# one opening, and a gap of 0.05 mm between two placements of it.
target_sources(test_geometry_base PRIVATE tests/test_geometry_check_imported.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_io)
add_test(NAME geometry.geometry_check_imported COMMAND test_geometry_base geometry_check_imported)
set_tests_properties(geometry.geometry_check_imported PROPERTIES TIMEOUT 300 SKIP_RETURN_CODE 77)
