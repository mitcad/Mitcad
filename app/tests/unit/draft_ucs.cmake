# SPDX-License-Identifier: MIT
# The user coordinate system in the drafting views (mitcad#4902): the UCS of
# the drafting view's answer, a point in its coordinates, where the UCS icon
# goes and the icon painted. Plain Qt on the offscreen platform.
target_sources(test_app PRIVATE tests/draft_ucs.cpp drawings/DraftingTiles.cpp drawings/DraftingTiles.hpp)
