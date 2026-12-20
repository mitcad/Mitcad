# SPDX-License-Identifier: MIT
# The Model tab's grid in the current UCS (mitcad#5015): the grid's points
# along the UCS's axes and what the log says of it. Plain Qt.
target_sources(test_app PRIVATE tests/draft_grid.cpp drawings/DraftingTiles.cpp drawings/DraftingTiles.hpp)
