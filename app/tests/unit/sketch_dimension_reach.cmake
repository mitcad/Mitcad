# SPDX-License-Identifier: MIT
# An angle's value placed out of the view while its arc crosses the view
# (mitcad#2809): plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_dimension_reach.cpp sketch/DimensionReach.cpp sketch/DimensionReach.hpp)
