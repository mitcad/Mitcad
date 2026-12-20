# SPDX-License-Identifier: MIT
# View › Component Colors' groupings (mitcad#5523): the palette index of a
# body under each grouping (ComponentColorGroups, browser/ComponentColors.hpp,
# header only; the palette is Theme.cpp's, already in test_app).
target_sources(test_app PRIVATE tests/component_color_grouping.cpp)
