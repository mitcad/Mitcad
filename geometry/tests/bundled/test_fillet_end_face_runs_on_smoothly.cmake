# SPDX-License-Identifier: MIT
# A block's top edge rounded up to an end face narrower than the rounding
# that runs on without a crease into a hollow (mitcad#5977): the rounding
# rolls on over the hollow, the volume removed exact. Run with
# MITCAD_TRACE_END_PLANES: no build may be tried that ends the rounding on
# the end face's plane (a design's three such edges spent 16 to 28 s on
# builds that gave nothing).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_end_face_runs_on_smoothly.cpp)
add_test(NAME geometry.fillet_end_face_runs_on_smoothly
         COMMAND test_geometry_fillet_a_e fillet_end_face_runs_on_smoothly)
set_tests_properties(geometry.fillet_end_face_runs_on_smoothly PROPERTIES TIMEOUT 300
                     ENVIRONMENT "MITCAD_TRACE_END_PLANES=1" FAIL_REGULAR_EXPRESSION "end planes: try")
