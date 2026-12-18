# SPDX-License-Identifier: MIT
# Wrap Body (mitcad#5024): a 20 x 10 x 2 mm plate wrapped at R = 50 mm into
# a 0.4 rad cylinder segment of 408 mm3 with exact cylinders, planes and
# lines where the map keeps them, its neutral face's area kept; a plate with
# a hole; the refusals in words; full turns (mitcad#5420): a strip and a row
# of hexagonal tiles closed into one valid ring, strips meeting end to end.
target_sources(test_geometry_surfaces PRIVATE tests/test_wrap_body.cpp)
add_test(NAME geometry.wrap_body COMMAND test_geometry_surfaces wrap_body)
set_tests_properties(geometry.wrap_body PROPERTIES TIMEOUT 300)
