# SPDX-License-Identifier: MIT
# The Sketch Palettes' folding section headings in the Floating layout
# (mitcad#5526): the heading's look, folding and unfolding, the state kept
# per section for the next palette and after a restart. Qt Widgets on the
# offscreen platform (framework/Theme.cpp is in test_app already).
target_sources(test_app PRIVATE tests/palette_sections.cpp sketch/PaletteSections.cpp sketch/PaletteSections.hpp)
