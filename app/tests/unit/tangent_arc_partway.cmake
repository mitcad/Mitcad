# SPDX-License-Identifier: MIT
# Tangent Arc from partway along a curve (mitcad#6025): plain plane geometry.
target_sources(test_app PRIVATE tests/tangent_arc_partway.cpp sketch/LineArcs.cpp sketch/LineArcs.hpp
                                sketch/SketchGeometry.cpp)
