# SPDX-License-Identifier: MIT
# A new drawing view's preview while it is placed (mitcad#5931): the model's
# drawing_view_preview answer read and moved with the pointer as the model
# places the view (its offset, grid and line), a projected view's side and
# an auxiliary view's side of its edge, and the preference's default; plain
# Qt Core. The sheet's code (DrawingSheetView.cpp, in other files' lists of
# test_app) calls it too.
target_sources(test_app PRIVATE tests/view_placing_preview.cpp drawings/ViewPlacingPreview.cpp
                                drawings/ViewPlacingPreview.hpp drawings/DrawingPreferences.cpp
                                drawings/DrawingPreferences.hpp)
