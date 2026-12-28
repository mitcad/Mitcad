# SPDX-License-Identifier: MIT
# Where a pattern's Direction arrows and Total Angle ring start (mitcad#3144):
# the original's place in the preview's element_points.
target_sources(test_app PRIVATE tests/pattern_seed.cpp commands/PatternPlaces.cpp commands/PatternPlaces.hpp)
