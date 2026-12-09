# SPDX-License-Identifier: MIT
# The analytic curves of a dressup's B-spline edges along a short arc
# (mitcad#3885): a 0.048 mm arc of radius 55 that OCCT's nearest fit takes
# for an ellipse touching it becomes its circle, and a plain ellipse stays
# an ellipse (canonical.hpp).
target_sources(test_geometry_chamfer PRIVATE tests/test_canonical_short_arc.cpp)
add_test(NAME geometry.canonical_short_arc COMMAND test_geometry_chamfer canonical_short_arc)
set_tests_properties(geometry.canonical_short_arc PROPERTIES TIMEOUT 300)
