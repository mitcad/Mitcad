# SPDX-License-Identifier: MIT
# The drafting view's tiles and the Model tab's drawing area (mitcad#4737):
# tiles kept by chunk token, painted where their space lies, the drawing
# area's windows and pixels against a stand-in of the model, and a
# background change painted again without a new tile request (mitcad#5227).
# Plain Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/drafting_tiles.cpp drawings/DraftingCanvas.cpp drawings/DraftingCanvas.hpp
                                drawings/DraftingTiles.cpp drawings/DraftingTiles.hpp drawings/DrawingSheetView.cpp
                                drawings/DrawingSheetView.hpp drawings/DrawingSheetViewDraft.cpp
                                drawings/DraftBackground.cpp drawings/DraftBackground.hpp
                                drawings/DraftConstraintMarks.cpp drawings/DraftConstraintMarks.hpp)
