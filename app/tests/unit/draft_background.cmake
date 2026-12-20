# SPDX-License-Identifier: MIT
# The backgrounds of 2D drafting (mitcad#5227): the ink and the marks'
# colors chosen from a light and a dark background color, the defaults, the
# choice saved and told once per change, its keys carried by Export
# Settings, the drawing area and the sheet taking a background. Plain Qt
# Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/draft_background.cpp drawings/DraftBackground.cpp drawings/DraftBackground.hpp
                                drawings/DraftingCanvas.cpp drawings/DraftingCanvas.hpp drawings/DraftingTiles.cpp
                                drawings/DraftingTiles.hpp drawings/DrawingSheetView.cpp drawings/DrawingSheetView.hpp
                                drawings/DrawingSheetViewDraft.cpp framework/SettingsTransfer.cpp
                                framework/SettingsTransfer.hpp)
