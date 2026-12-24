# SPDX-License-Identifier: MIT
# Snap to Grid for a new view's placing click, a viewing arrow's drag and
# Auxiliary View's edge hover (mitcad#5970) on the sheet view. Plain Qt
# Widgets on the offscreen platform; the tools' sources come with
# drawing_tools.cmake.
target_sources(test_app PRIVATE tests/drawing_grid_place.cpp drawings/DrawingSheetView.cpp
                                drawings/DrawingSheetView.hpp)
