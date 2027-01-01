# SPDX-License-Identifier: MIT
# A coil of round wire as thick as its pitch, its turns touching, with legs of
# the same wire joined to its ends, and a coil with a flat end cut back from its
# ends; a spring's view for a drawing stopped
# by a cancel inside the hidden-line removal, and the view of one of 46.5 turns
# within its time (mitcad#8169).
target_sources(test_geometry_loft_shell PRIVATE tests/test_closed_spring.cpp)
target_link_libraries(test_geometry_loft_shell PRIVATE mitcad_test_time_scale)
add_test(NAME geometry.closed_spring COMMAND test_geometry_loft_shell closed_spring)
set_tests_properties(geometry.closed_spring PROPERTIES TIMEOUT 100 ENVIRONMENT "MITCAD_BOOLEAN_TRACE=1")
add_test(NAME geometry.drawing_cancel COMMAND test_geometry_loft_shell drawing_cancel)
set_tests_properties(geometry.drawing_cancel PROPERTIES TIMEOUT 60)
add_test(NAME geometry.spring_view COMMAND test_geometry_loft_shell spring_view)
set_tests_properties(geometry.spring_view PROPERTIES TIMEOUT 100)
