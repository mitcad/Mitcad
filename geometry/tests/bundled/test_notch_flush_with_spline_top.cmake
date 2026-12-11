# SPDX-License-Identifier: MIT
# A box notch flush with the top of an extruded spline (mitcad#4249, OCCT
# port patch 4249): MitCad's Cut gives 7 faces, the notch's 4 among them,
# with no vertex merged across the notch (largest vertex tolerance under
# 1e-4); a result vertex whose tolerance is out of all proportion to the
# operands is found (detail::stretched_vertex).
target_sources(test_geometry_booleans PRIVATE tests/test_notch_flush_with_spline_top.cpp)
add_test(NAME geometry.notch_flush_with_spline_top COMMAND test_geometry_booleans notch_flush_with_spline_top)
set_tests_properties(geometry.notch_flush_with_spline_top PROPERTIES TIMEOUT 300)
