# SPDX-License-Identifier: MIT
# Flatten (mitcad#6260): a whole cone to its apex laid flat as one sector
# whose arc is as long as its base circle, opened at its own seam and at a
# point; a cylinder's band with holes; a cone and plane triangles as one net
# with its folds and a cut edge; faces without a fold; the refusals in words.
target_sources(test_geometry_surfaces PRIVATE tests/test_flatten.cpp)
add_test(NAME geometry.flatten COMMAND test_geometry_surfaces flatten)
set_tests_properties(geometry.flatten PROPERTIES TIMEOUT 300)
