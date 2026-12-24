# SPDX-License-Identifier: MIT
# Texts of 2D drafting (mitcad#4744): the in-place text editor's keys, its
# formatting toolbar and keys (mitcad#5248), a text run's style read from a
# tile and its font asked of the resolver once. DraftingTiles.cpp comes with
# tests/unit/drafting_tiles.cmake; the toolbar's card, its layout and the
# keys' places by their own sources, and what the card calls.
target_sources(test_app PRIVATE tests/draft_text.cpp drawings/DraftTextEditor.cpp drawings/DraftTextEditor.hpp
               drawings/DraftTextToolbar.cpp drawings/DraftTextToolbar.hpp framework/FlowLayout.cpp
               framework/FlowLayout.hpp framework/GlassCard.cpp framework/GlassCard.hpp framework/KeyPosition.cpp
               framework/KeyPosition.hpp framework/ChromeStyle.cpp framework/ChromeStyle.hpp
               framework/UiSizes.cpp framework/UiSizes.hpp)
