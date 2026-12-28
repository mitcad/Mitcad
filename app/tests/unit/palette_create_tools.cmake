# SPDX-License-Identifier: MIT
# Defaults, counts, pins first, the ribbon's order, at most 14.
target_sources(test_app PRIVATE tests/palette_create_tools.cpp sketch/PaletteCreateTools.cpp
               sketch/PaletteCreateTools.hpp framework/MenuSort.cpp framework/MenuSort.hpp
               framework/Language.cpp framework/Language.hpp)
