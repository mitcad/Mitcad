# SPDX-License-Identifier: MIT
# Defaults, counts, pins first, the ribbon's order, at most 14, and the "…"
# menus' lists (mitcad#5482, sorted with Sort menus' collation).
target_sources(test_app PRIVATE tests/palette_create_tools.cpp sketch/PaletteCreateTools.cpp
               sketch/PaletteCreateTools.hpp framework/MenuSort.cpp framework/MenuSort.hpp
               framework/Language.cpp framework/Language.hpp)
