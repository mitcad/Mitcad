# SPDX-License-Identifier: MIT
# The picked regions' highlights that stay as they are drawn, counted
# (mitcad#6402; view/RegionHighlights.hpp, header only).
target_sources(test_app PRIVATE tests/region_highlights.cpp view/RegionHighlights.hpp)
