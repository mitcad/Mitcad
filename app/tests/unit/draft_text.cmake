# SPDX-License-Identifier: MIT
# Texts of 2D drafting (mitcad#4744): the in-place text editor's keys, a
# text run's style read from a tile and its font asked of the resolver
# once. DraftingTiles.cpp comes with tests/unit/drafting_tiles.cmake.
target_sources(test_app PRIVATE tests/draft_text.cpp drawings/DraftTextEditor.cpp drawings/DraftTextEditor.hpp)
