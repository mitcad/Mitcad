# SPDX-License-Identifier: MIT
# Measure's sketch curves (mitcad#3702): a curve's facts off its edge, the
# sketch's frame, the circle of a pick and the order of a chain or a loop;
# Qt Core and OCCT's edges.
target_sources(test_app PRIVATE tests/measure_curves.cpp framework/MeasureCurves.cpp framework/MeasureCurves.hpp)
target_link_libraries(test_app PRIVATE TKTopAlgo TKBRep TKG3d TKMath)
