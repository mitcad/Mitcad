# SPDX-License-Identifier: MIT
# Where a pattern's Direction arrows and Total Angle ring start (mitcad#3144):
# the original's place in the preview's element_points, the picked middle
# before a preview.
target_sources(test_app PRIVATE tests/pattern_seed.cpp commands/PatternPlaces.cpp commands/PatternPlaces.hpp)
