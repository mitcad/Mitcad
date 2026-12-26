# SPDX-License-Identifier: MIT
# The sketch's own point held where a derived offset computes one, for the
# constraint tools and Sketch Dimension (mitcad#6424): plain Qt Core on the
# sketch model's data (framework/Selection.cpp is in test_app already).
target_sources(test_app PRIVATE tests/sketch_offset_points.cpp sketch/OffsetPoints.cpp sketch/OffsetPoints.hpp)
