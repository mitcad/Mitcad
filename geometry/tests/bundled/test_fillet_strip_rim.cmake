# SPDX-License-Identifier: MIT
# Roundings wider than strips that end in a point at both ends, each ball
# resting on its strip's far edge (mitcad#4251, a lamp shade's rounding
# rebuilt from its numbers): one valid solid, each rounding named after its
# edge, the sections' exact points on the result, the volume change the
# design's.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_strip_rim.cpp)
add_test(NAME geometry.fillet_strip_rim COMMAND test_geometry_fillet_o_s fillet_strip_rim)
set_tests_properties(geometry.fillet_strip_rim PROPERTIES TIMEOUT 300)
