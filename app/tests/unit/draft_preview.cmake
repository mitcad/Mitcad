# SPDX-License-Identifier: MIT
# Live previews of the 2D drafting commands (mitcad#5542): the
# drafting_preview answer read, its log line, the rubber band and the
# entities painted, and the previewer asking once per frame against a
# stand-in of the query. Plain Qt Core and Gui.
target_sources(test_app PRIVATE tests/draft_preview.cpp drawings/DraftPreview.cpp drawings/DraftPreview.hpp
                                drawings/DraftingTiles.cpp drawings/DraftingTiles.hpp
                                drawings/DraftBackground.cpp drawings/DraftBackground.hpp)
