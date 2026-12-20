# SPDX-License-Identifier: MIT
# 2D drafting selection and grips in the view (mitcad#4739): the
# drafting_select commands of a click, Tab and a drag, the
# drafting_selection answer read, the grip under the pointer, the
# highlight and grips painted, and the Classic drafting selection
# preference. Plain Qt Core and Gui.
target_sources(test_app PRIVATE tests/draft_selection.cpp drawings/DraftSelection.cpp drawings/DraftSelection.hpp
                                drawings/DraftingTiles.cpp drawings/DraftingTiles.hpp)
