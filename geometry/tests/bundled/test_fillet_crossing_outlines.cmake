# SPDX-License-Identifier: MIT
# The concave arc between two extrusions from one sketch whose outlines
# cross (GitHub #1990, mitcad#6955): two circles, and a circle with a closed
# B-spline, each extrusion from two of the sketch's three regions. The sides'
# seams or pieces then meet the arc at its ends. Rounded and bevelled over a
# range of sizes, each one valid closed solid of the exact added volume,
# ending on the lower one's side.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_crossing_outlines.cpp)
add_test(NAME geometry.fillet_crossing_outlines COMMAND test_geometry_fillet_o_s fillet_crossing_outlines)
# (The trace says where the seams went and at which step an end gave up.)
set_tests_properties(geometry.fillet_crossing_outlines PROPERTIES TIMEOUT 100
                     ENVIRONMENT "MITCAD_TRACE_END_PLANES=1")
